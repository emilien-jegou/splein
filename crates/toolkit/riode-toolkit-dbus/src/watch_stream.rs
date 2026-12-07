// Responsibility: A match-rule message stream whose wait a head's death can end.

// A blocking `MessageIterator` parks on `next` until the peer speaks, so a
// collector that ends only when its stream ends outlives the object it watches:
// a tray item unregistered while its menu is silent keeps a thread and a bus
// match rule for the connection's lifetime. The wait therefore has to race a
// stop flag — the same 100 ms timer the property collector uses, in one place.

use crate::cancel::{Cancel, Cancelled};
use crate::connection::DBusConnection;
use riode_toolkit_common::HookError;
use futures_lite::StreamExt as _;

/// A match-rule message stream stopped by a flag.
pub struct WatchedMessages {
    stream: zbus::MessageStream,
    stop: Cancel,
}

/// A watch's stop flag, holdable after the stream is gone.
///
/// The reader half: `stop()` ends the wait from anywhere, and `is_stopped()` is
/// how an owner (or a test) learns the collector is on its way out. It holds the
/// flag, not the stream, so holding one does not keep the watch alive.
#[derive(Clone, Default)]
pub struct WatchStop(Cancel);

impl WatchStop {
    /// Requests the collector stop. Idempotent.
    pub fn stop(&self) {
        self.0.cancel();
    }

    /// Whether the stop was requested.
    pub fn is_stopped(&self) -> bool {
        self.0.is_cancelled()
    }
}

impl WatchedMessages {
    /// Subscribes to `rule` on `conn`, for as long as `stop` says.
    pub fn new(
        conn: &DBusConnection,
        rule: zbus::MatchRule<'_>,
        stop: WatchStop,
    ) -> Result<Self, HookError> {
        let stream = zbus::block_on(zbus::MessageStream::for_match_rule(
            rule,
            conn.connection().inner(),
            None,
        ))
        .map_err(|error| HookError::Backend(format!("match rule: {error}")))?;
        Ok(Self {
            stream,
            stop: stop.0,
        })
    }

    /// The next message, or `None` once the stop was requested or the stream
    /// ended. A malformed frame is skipped, never the end of the watch.
    pub fn next_message(&mut self) -> Option<zbus::Message> {
        loop {
            match self.stop.race(self.stream.next()) {
                Err(Cancelled) | Ok(None) => return None,
                Ok(Some(Ok(message))) => return Some(message),
                Ok(Some(Err(_))) => continue,
            }
        }
    }

    /// Whether the stop was requested (so a caller can tell "we stopped it" from
    /// "the peer went away" after [`WatchedMessages::next_message`] answers `None`).
    pub fn is_stopped(&self) -> bool {
        self.stop.is_cancelled()
    }
}
