// Responsibility: Wire-to-native types for the notifications server.

/// Client-supplied urgency (`urgency` hint, wire u8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

impl Urgency {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: u8) -> Self {
        match wire {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }
}

/// Why a notification left the screen (`NotificationClosed`, wire u32).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseReason {
    /// Timed out (or the daemon expired it).
    #[default]
    Expired,
    /// The user dismissed it.
    Dismissed,
    /// The client closed it via `CloseNotification`.
    ClosedByCall,
}

/// One action of a notification (`actions` array pairs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationAction {
    /// The action key the client waits for.
    pub id: String,
    /// The human label.
    pub label: String,
}

/// One raw image from the `icon_data` hint (spec 2.1 ARGB32/BGRA layout).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawImage {
    pub width: i32,
    pub height: i32,
    /// Bytes per row (may exceed width * 4: rows are padded).
    pub rowstride: i32,
    pub has_alpha: bool,
    pub bits_per_sample: i32,
    pub channels: i32,
    /// BGRA pixel data, top-down, padded rows.
    pub data: Vec<u8>,
}

impl RawImage {
    /// Reads the spec-2.1 `icon_data` hint layout: (w i32, h i32, rowstride
    /// i32, has_alpha b, bits_per_sample i32, channels i32, data ay).
    #[allow(clippy::too_many_arguments)] // the spec's icon_data layout is a 7-tuple
    pub fn from_hint(
        width: i32,
        height: i32,
        rowstride: i32,
        has_alpha: bool,
        bits_per_sample: i32,
        channels: i32,
        data: Vec<u8>,
    ) -> Option<Self> {
        (width > 0 && height > 0 && rowstride >= width * channels && !data.is_empty()).then_some(Self {
            width,
            height,
            rowstride,
            has_alpha,
            bits_per_sample,
            channels,
            data,
        })
    }
}
