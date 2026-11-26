// Responsibility: Summing row offsets into the one transform a row draws with.

use riode::foundation::Transform;
use riode::prelude::*;

/// Sums two vertical offsets into the one transform a row is drawn with.
pub(super) fn offset(
    flip: impl SignalRead<Transform> + 'static,
    follow: impl SignalRead<Transform> + 'static,
) -> Computed<Transform> {
    computed!(move || {
        let a = flip.get();
        let b = follow.get();
        Transform::from_translation(a.tx + b.tx, a.ty + b.ty)
    })
}
