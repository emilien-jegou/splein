// Responsibility: What a gesture's release does to a viewport — spring a pulled band back, or carry
// a lifted finger's speed into a coast.

use super::bindings::ScrollBindings;
use super::channel::ScrollAxisChannel;
use riode_core::foundation::Point;
use riode_core::input::{Propagation, WheelInfo};

/// Slowest lift, in px/s, that coasts. Below it a gesture ended at rest, and a coast would be
/// inventing motion from the last few pixels of a scroll that was already stopping.
const COAST_FLOOR: f32 = 250.0;

/// The fingers lifted.
///
/// An axis that pulled into its band has something to return, and returning it *is* the rubber
/// band's trip home — that comes first, and a banded axis never coasts, because a coast would send
/// the content further out instead of back. An axis that ended inside its bounds carries the speed
/// the platform measured into a fling, which is the inertia macOS sends as further events and
/// Wayland does not: there the gesture simply ends and the content keeps going.
pub(super) fn end(bindings: &ScrollBindings, wheel: &WheelInfo) -> Propagation {
    let mut claimed = false;
    for channel in bindings.enabled() {
        let mut motion = channel.motion.borrow_mut();
        let was = motion.regime;
        motion.spring_back();
        if motion.regime != was {
            claimed = true;
            bindings.publish(channel, &motion);
            continue;
        }
        if let Some(release) = wheel.release.filter(|_| wheel.precise) {
            // `pull` takes the platform's sign and negates it; the speed arrives in the same sign,
            // so the coast is inverted the same way.
            let speed = -speed_of(bindings, channel, wheel, release);
            let cap = motion.gesture_cap();
            let speed = speed.clamp(-cap, cap);
            if speed.abs() >= COAST_FLOOR {
                motion.fling(speed);
                claimed = true;
            }
        }
        bindings.publish(channel, &motion);
    }
    if claimed {
        Propagation::Stop
    } else {
        Propagation::Bubble
    }
}

/// The lift's speed as the channel that took the deltas sees it.
///
/// Mapped exactly as `ScrollBindings::pull` maps its delta, so a strip that answers a plain vertical
/// wheel coasts from the vertical flick that moved it.
fn speed_of(
    bindings: &ScrollBindings,
    channel: &ScrollAxisChannel,
    wheel: &WheelInfo,
    release: Point,
) -> f32 {
    if bindings.axes.x && !bindings.axes.y {
        return if wheel.delta_x != 0.0 {
            release.x
        } else {
            release.y
        };
    }
    if channel.is_horizontal() {
        release.x
    } else {
        release.y
    }
}
