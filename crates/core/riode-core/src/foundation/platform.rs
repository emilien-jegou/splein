// Responsibility: The platform facts every layer animates or scales against — the device pixel
// ratio, resolved against the session that is building, and the reduced-motion preference.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// The window's device pixel ratio, published by the engine on every change.
static SCALE_FACTOR_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32.to_bits()

/// The platform's reduced-motion preference.
static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// The kind of delta the last scroll reported, as a [`ScrollDelta`] discriminant.
static SCROLL_DELTA: AtomicU8 = AtomicU8::new(ScrollDelta::Unknown as u8);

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

/// The device pixel ratio of the window being built for, or `1.0` before any window reports one.
///
/// **Session first, process second.** The process-wide value is a fallback for code that runs with
/// no window at all, and it is the wrong answer whenever there is more than one: the writer is
/// whichever window changed density last, so a two-window app sized one window's intrinsic bitmaps
/// against the other's ratio — 3000 px read as 1500 logical px in one and 3000 in the other, from
/// the same builder. The session's own ratio lives on its runtime, which is the one handle a builder
/// can reach without being handed the engine; the process value stays for the case where no session
/// is driving, and for readers outside any build (a probe, a test, a tool).
///
/// This is the one place `foundation` reads upward into `reactive`, and it earns it: the alternative
/// is threading a density parameter through every element constructor, which is a worse inversion —
/// an author's `<Image>` would have to be handed a window.
pub fn scale_factor() -> f32 {
    if let Some(runtime) = crate::reactive::ambient::current_runtime() {
        let scale = runtime.borrow().viewport().scale;
        if scale.is_finite() && scale > 0.0 {
            return scale;
        }
    }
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

/// The kind of delta the last scroll reported.
///
/// This is an *input* fact, not a policy: a wheel sends lines and a touch surface sends the finger's
/// own distance, and the platform says which on every event. What a widget does about it — which
/// device that means, and which bar that device wants — is the widget layer's question, so the
/// scrollbar's four words live with the scrollbar.
///
/// `Unknown` until something scrolls, and the permanent answer on a platform that cannot tell the
/// two apart: X11 reports a fractional line delta for both, and a guess in either direction is worse
/// than saying nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ScrollDelta {
    #[default]
    Unknown = 0,
    /// The platform reported a pixel delta: a touch surface's own distance.
    Precise = 1,
    /// The platform reported lines: a wheel's notch.
    Notched = 2,
}

/// Records the kind of delta the last scroll reported.
///
/// Published by the runner, which is the only layer that sees the platform's own delta kind — the
/// one writer in an app. It is `pub` for the same reason `set_scale_factor` and `set_reduced_motion`
/// are: a headless harness driving a wheel has to be able to say what the platform said.
pub fn set_last_scroll_delta(delta: ScrollDelta) {
    SCROLL_DELTA.store(delta as u8, Ordering::Relaxed);
}

/// The kind of delta the last scroll reported, or `Unknown` before anything scrolls.
pub fn last_scroll_delta() -> ScrollDelta {
    match SCROLL_DELTA.load(Ordering::Relaxed) {
        1 => ScrollDelta::Precise,
        2 => ScrollDelta::Notched,
        _ => ScrollDelta::Unknown,
    }
}
