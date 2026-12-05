// Responsibility: The `use_scroll_tracks` hook — retaining one track axis across rebuilds and attaching
// the epoch signal its writes bump.

use super::imports::*;
use super::ScrollTrack;

/// Retains one track axis for the life of this hook slot, so a rebuild does not reset a resize.
///
/// `init` is the axis's value the first time the slot runs; every later rebuild returns the retained
/// tracks and ignores it, because the app has been writing to them since. The epoch signal is
/// allocated on every run — unconditionally, before the slot is taken — so the hook order stays
/// fixed whatever `init` turns out to be.
///
/// Writes through the returned [`ScrollTrack`] bump the epoch; reads do not. A consumer subscribes to
/// [`ScrollTrack::epoch`] to re-place its slots when a resize or a structural edit lands, which is why
/// the epoch is a separate signal and not a `Computed` over the geometry.
pub fn use_scroll_tracks(init: ScrollTrack) -> ScrollTrack {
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
    let tracks = init.with_epoch(epoch);
    if scope.is_stable() {
        remember_value(&scope, slot, &tracks);
    }
    tracks
}
