// Responsibility: The platform facts every layer animates or scales against — the device pixel
// ratio, resolved against the session that is building, and the reduced-motion preference.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// The window's device pixel ratio, published by the engine on every change.
static SCALE_FACTOR_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32.to_bits()

/// The platform's reduced-motion preference.
static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// What the last scroll came from, as a [`ScrollDevice`] discriminant.
static SCROLL_DEVICE: AtomicU8 = AtomicU8::new(ScrollDevice::Unknown as u8);

/// The style a viewport inherits when it states none: the app's answer, or `Automatic`.
static DEFAULT_SCROLLER_STYLE: AtomicU8 = AtomicU8::new(ScrollerStyle::Automatic as u8);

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

/// What the last scroll came from.
///
/// A wheel **steps** and a touch surface **carries**: the first needs a bar it can grab, the second
/// is the whole interface by itself. The bar's style is the one thing that differs, which is why this
/// is a fact the platform publishes and the elements read rather than something a view declares.
///
/// `Unknown` is the honest default and the permanent answer on a platform that cannot tell a wheel
/// from a trackpad — X11 collapses both into a notched delta — and it resolves to an overlay, because
/// inferring "mouse" from "notched" would put a permanent bar over every X11 trackpad's content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ScrollDevice {
    #[default]
    Unknown = 0,
    /// Discrete steps: a wheel, or a Magic Mouse's scroll surface reported as lines.
    Mouse = 1,
    /// Continuous deltas and a lift: two fingers on glass.
    Trackpad = 2,
    /// A finger on a touchscreen. Reserved: nothing reports it yet.
    Touch = 3,
    /// A pen or tablet puck. Reserved: nothing reports it yet.
    Pen = 4,
}

impl ScrollDevice {
    /// The bar this device wants.
    ///
    /// One rule, in one place: everything continuous and everything unknown is an overlay, and only
    /// a device that steps gets the permanent bar — because a bar that fades is a bar a wheel cannot
    /// grab, while an overlay is what a continuous device expects.
    pub const fn style(self) -> ScrollerStyle {
        match self {
            Self::Mouse => ScrollerStyle::Always,
            Self::Trackpad | Self::Touch | Self::Pen | Self::Unknown => ScrollerStyle::Overlay,
        }
    }
}

/// The bar's style, in the four words the platform's own settings pane uses.
///
/// `Automatic` is a *value*, not a function named after AppKit's `preferredScrollerStyle`: the
/// platform's opinion is one arm of the same vocabulary, which is what lets the prop, the default and
/// an app's own choice be compared, stored and tested as one thing.
///
/// The default is `Automatic`; a viewport that states nothing inherits
/// [`default_scroller_style`], which is the app's answer when it gave one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ScrollerStyle {
    /// The last input device decides — see [`ScrollDevice::style`].
    #[default]
    Automatic = 0,
    /// An overlay: shows on scroll, fades after `FADE_DELAY`, holds and thickens while the pointer is
    /// on the bar. macOS calls this "When scrolling".
    Overlay = 1,
    /// Always there, at full opacity, and never taking layout space — see [`Self::reserve_space`].
    /// macOS calls this "Always".
    Always = 2,
    /// No bar at all. The viewport still scrolls.
    Hidden = 3,
}

impl ScrollerStyle {
    /// `Automatic` against the last device; every other value is itself.
    ///
    /// Read where the decision is made, never cached: the device can change between two frames, and a
    /// style captured at mount would keep the bar the previous device wanted.
    pub fn resolved(self) -> Self {
        match self {
            Self::Automatic => scroll_device().style(),
            other => other,
        }
    }

    /// Whether a bar is drawn at all.
    pub fn shown(self) -> bool {
        self.resolved() != Self::Hidden
    }

    /// Whether the bar fades when the scroll stops.
    pub fn fades(self) -> bool {
        self.resolved() == Self::Overlay
    }

    /// Whether the bar reserves layout space.
    ///
    /// Always `false`, deliberately, and this method exists to say so: AppKit's `legacy` style is a
    /// real subview that narrows the content view, and copying that would reflow every box in the
    /// page the moment a person touches a trackpad after using a mouse. One bar drawn over the
    /// content is the cheaper wrong answer.
    pub const fn reserve_space(self) -> bool {
        false
    }
}

/// Records what the last scroll came from. Written by the runner, which is the only layer that sees
/// the platform's own delta kind.
pub(crate) fn set_scroll_device(device: ScrollDevice) {
    SCROLL_DEVICE.store(device as u8, Ordering::Relaxed);
}

/// What the last scroll came from, or `Unknown` before anything scrolls.
pub fn scroll_device() -> ScrollDevice {
    match SCROLL_DEVICE.load(Ordering::Relaxed) {
        1 => ScrollDevice::Mouse,
        2 => ScrollDevice::Trackpad,
        3 => ScrollDevice::Touch,
        4 => ScrollDevice::Pen,
        _ => ScrollDevice::Unknown,
    }
}

/// Records the style a viewport inherits when it states none.
pub fn set_default_scroller_style(style: ScrollerStyle) {
    DEFAULT_SCROLLER_STYLE.store(style as u8, Ordering::Relaxed);
}

/// The style a viewport inherits when it states none: the app's answer, or `Automatic`.
pub fn default_scroller_style() -> ScrollerStyle {
    match DEFAULT_SCROLLER_STYLE.load(Ordering::Relaxed) {
        1 => ScrollerStyle::Overlay,
        2 => ScrollerStyle::Always,
        3 => ScrollerStyle::Hidden,
        _ => ScrollerStyle::Automatic,
    }
}

#[cfg(test)]
#[path = "scroller_style_tests.rs"]
mod scroller_style_tests;
