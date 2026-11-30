// Responsibility: Whether the machine can reach the network, as a signal.

use riode_core::reactive::hooks::{use_interval, use_signal};
use riode_core::reactive::signal::Signal;

/// Where the answer comes from.
///
/// One trait so `tk-network` can replace the probe with NetworkManager's own
/// view later without a call site changing.
pub trait Connectivity: 'static {
    /// Whether a route to the outside world exists right now.
    fn online(&self) -> bool;
}

/// A probe that reads the kernel's routing table.
pub struct RouteProbe;

impl Connectivity for RouteProbe {
    fn online(&self) -> bool {
        default_route_present()
    }
}

/// Whether a default route exists on a non-loopback interface.
///
/// Reads `/proc/net/route` (Linux); elsewhere it reports online, because
/// guessing "offline" from a missing file would silently disable every refetch.
fn default_route_present() -> bool {
    let Ok(table) = std::fs::read_to_string("/proc/net/route") else {
        return true;
    };
    table.lines().skip(1).any(|line| {
        let mut fields = line.split_whitespace();
        let interface = fields.next().unwrap_or_default();
        let destination = fields.next().unwrap_or_default();
        let _gateway = fields.next();
        let flags = fields.next().unwrap_or("0");
        let up = u32::from_str_radix(flags, 16).map(|bits| bits & 1 == 1).unwrap_or(false);
        destination == "00000000" && up && interface != "lo"
    })
}

/// Connectivity as a signal, re-probed on a slow tick.
///
/// Polled rather than watched: a network transition has no portable event
/// without a daemon, and two seconds of latency on "you are offline" is
/// invisible next to the request that would have failed anyway.
pub fn use_online() -> Signal<bool> {
    let online = use_signal(RouteProbe.online());
    use_interval(2.0, move || {
        let next = RouteProbe.online();
        if online.get() != next {
            online.set(next);
        }
    });
    online
}
