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
    ///
    /// Rejects geometry the pixel data cannot back — a malformed hint must not
    /// hand the shell an image whose declared rows run past its buffer.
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
        // Bits per sample and the channel count are part of the geometry; a
        // negative `channels` would otherwise make the row check trivially true.
        let bytes_per_pixel = (bits_per_sample / 8).max(0) as i64 * channels.max(0) as i64;
        let needed = if height > 1 {
            (height - 1) as i64 * rowstride as i64 + width as i64 * bytes_per_pixel
        } else {
            width as i64 * bytes_per_pixel
        };
        let valid = width > 0
            && height > 0
            && bits_per_sample > 0
            && bits_per_sample % 8 == 0
            && channels > 0
            && rowstride as i64 >= width as i64 * bytes_per_pixel
            && !data.is_empty()
            && data.len() as i64 >= needed;
        valid.then_some(Self {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malformed_icon_data_hint_is_rejected() {
        // A negative `channels` made the old row check trivially true.
        assert!(RawImage::from_hint(4, 4, 16, true, 8, -1, vec![0; 16]).is_none());
        // A non-byte-multiple of bits per sample is not a spec image.
        assert!(RawImage::from_hint(4, 4, 16, true, 3, 4, vec![0; 16]).is_none());
        // The data must back the declared rows: 3 rows of 16 bytes cannot
        // cover height 4.
        assert!(RawImage::from_hint(4, 4, 16, true, 8, 4, vec![0; 3 * 16]).is_none());
        // A well-formed hint passes, padded rowstride included.
        assert!(RawImage::from_hint(4, 4, 16, true, 8, 4, vec![0; 4 * 16]).is_some());
        // A padded last row (data longer than the minimum) passes too.
        assert!(RawImage::from_hint(3, 2, 16, false, 8, 4, vec![0; 32]).is_some());
    }
}

/// Headward events from the wire daemon, applied by [`NotificationServer::apply`].
#[derive(Clone)]
#[allow(clippy::large_enum_variant)] // the notification is the event's payload
pub enum ServerEvent {
    /// A client's `Notify` landed (id already assigned, replace resolved at the head).
    Notify {
        id: u32,
        notification: crate::notification::Notification,
    },
    /// A client asked to close `id`.
    Closed {
        id: u32,
    },
}

/// Capabilities, set before any client connects (the spec rule).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerCapabilities {
    pub body_markup: bool,
    pub actions: bool,
    pub inline_reply: bool,
    pub image: bool,
}

impl ServerCapabilities {
    /// The spec capability strings these advertise.
    pub fn wire(&self) -> Vec<String> {
        let mut caps = vec!["body".to_string()];
        if self.actions {
            caps.push("actions".to_string());
        }
        if self.body_markup {
            caps.push("body-markup".to_string());
        }
        if self.inline_reply {
            caps.push("inline-reply".to_string());
        }
        if self.image {
            caps.push("icon-static".to_string());
            caps.push("icon-multi".to_string());
        }
        caps
    }
}
