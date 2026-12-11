// Responsibility: The bar's style — the four words macOS states, the device they resolve against, and
// the process-wide default a viewport inherits.

//! A scrollbar's appearance is the widget's business, so its vocabulary lives here rather than in
//! `riode_core::foundation`, where it used to sit beside `reduced_motion` and forced the app-level
//! door to be a field on core's `AppConfig`. What core keeps is the *input* fact this turns on —
//! whether the last scroll delta was a wheel's notch or a surface's own distance
//! (`riode_core::foundation::ScrollDelta`) — because that is the one thing the runner actually sees.
//!
//! The platform's answer is a value, not a function named after AppKit's
//! `+[NSScroller preferredScrollerStyle]`: `Automatic` is one arm of the same enum, which is what
//! lets the prop, the default and an app's own choice be compared, stored and tested as one thing.

use riode_core::foundation::{last_scroll_delta, ScrollDelta};
use std::sync::atomic::{AtomicU8, Ordering};

/// What the last scroll came from.
///
/// A wheel **steps** and a touch surface **carries**: the first needs a bar it can grab, the second
/// is the whole interface by itself. `Unknown` is the honest default and the permanent answer where
/// the platform cannot tell the two apart.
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
    /// The device behind the last scroll, from the delta kind core records.
    ///
    /// A precise delta is a surface carrying the finger; a notched one is a wheel stepping. Nothing
    /// reports touch or pen yet, so they are arms of the enum with no producer.
    pub fn last() -> Self {
        match last_scroll_delta() {
            ScrollDelta::Precise => Self::Trackpad,
            ScrollDelta::Notched => Self::Mouse,
            ScrollDelta::Unknown => Self::Unknown,
        }
    }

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
/// The default is `Automatic`; a viewport that states nothing inherits [`default_scroller_style`],
/// which is the app's answer when it gave one.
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
            Self::Automatic => ScrollDevice::last().style(),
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

/// The style a viewport inherits when it states none: the app's answer, or `Automatic`.
static DEFAULT_SCROLLER_STYLE: AtomicU8 = AtomicU8::new(ScrollerStyle::Automatic as u8);

/// Records the style a viewport inherits when it states none.
///
/// This is the app-level door: call it before the first frame, and every `<scroll>` that states no
/// `scrollbar` inherits it. It is a free function rather than a builder field because the answer is a
/// widget preference, and core's `AppConfig` no longer knows the widget.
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
#[path = "style_tests.rs"]
mod style_tests;
