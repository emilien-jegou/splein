// Responsibility: Process-wide platform facts every layer animates or scales against — the device
// pixel ratio and the reduced-motion preference.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The window's device pixel ratio, published by the engine on every change.
static SCALE_FACTOR_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32.to_bits()

/// The platform's reduced-motion preference.
static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// Records the window's device pixel ratio.
///
/// Published here rather than only on the engine because an element builder runs
/// before any engine handle is in scope, and sizing an intrinsic asset needs the
/// ratio: a 3000 px bitmap is 1500 logical px on a 2× display, not 3000.
pub fn set_scale_factor(scale: f32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    SCALE_FACTOR_BITS.store(scale.to_bits(), Ordering::Relaxed);
}

/// The device pixel ratio: `1.0` until the platform reports otherwise.
pub fn scale_factor() -> f32 {
    f32::from_bits(SCALE_FACTOR_BITS.load(Ordering::Relaxed))
}

/// Records the platform's reduced-motion preference.
///
/// One writer at the process level, read by every layer that glides: the motion
/// primitives in `riode-elements` and the view helpers in `riode-input`. The two
/// used to keep separate globals, so a preference set through one reached only
/// half the animations.
pub fn set_reduced_motion(reduced: bool) {
    REDUCED_MOTION.store(reduced, Ordering::Relaxed);
}

/// Whether animations should jump instead of gliding.
pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}
