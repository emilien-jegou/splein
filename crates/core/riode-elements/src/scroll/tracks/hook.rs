// Responsibility: `ScrollTrack::bind` — retaining one track axis across rebuilds and attaching the
// epoch signal its writes bump.

use super::imports::*;
use super::ScrollTrack;

impl ScrollTrack {
    /// Binds this axis to the node being built: it lives for this hook slot, so a rebuild does not
    /// reset a resize.
    ///
    /// The subject is the axis, so the verb is a method on it — `ScrollTrack::uniform(24.0).bind()`.
    /// Every later rebuild returns the retained axis and ignores this one, because the app has been
    /// writing to it since. The epoch signal is allocated on every run — unconditionally, before the
    /// slot is taken — so the hook order stays fixed whatever the axis turns out to be.
    ///
    /// Writes through the returned [`ScrollTrack`] bump the epoch; reads do not. A consumer
    /// subscribes to [`ScrollTrack::epoch`] to re-place its slots when a resize or a structural edit
    /// lands, which is why the epoch is a separate signal and not a `Computed` over the geometry.
    pub fn bind(self) -> ScrollTrack {
        let Some(scope) = current_scope() else {
            no_scope()
        };
        let epoch = use_signal(0u64);
        let slot = next_slot(&scope);
        if scope.is_stable() {
            if let Some(existing) = recall_value::<ScrollTrack>(&scope, slot) {
                return existing;
            }
        }
        let tracks = self.with_epoch(epoch);
        if scope.is_stable() {
            remember_value(&scope, slot, &tracks);
        }
        tracks
    }
}
