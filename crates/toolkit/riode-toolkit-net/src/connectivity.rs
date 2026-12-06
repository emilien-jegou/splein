// Responsibility: Whether the machine can reach the network, as a signal.

use riode_core::reactive::hooks::{use_interval, use_signal};
use riode_core::reactive::signal::Signal;

/// Whether the outside world is reachable — and whether we know.
///
/// Three answers, because two were a lie: a routing table that cannot be read is
/// neither online nor offline, and a `bool` has no room to say so. It used to
/// answer `true` there, which is the answer that *suppresses* every offline path
/// in the toolkit — no refetch on reconnect, no degraded state — so the machine
/// looked online precisely when nothing could be known. A malformed line failed
/// the other way and reported offline for a machine that was fine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reachability {
    /// A default route on a non-loopback interface.
    Online,
    /// The table was read, and holds no such route.
    Offline,
    /// The table could not be read at all, so neither answer is known.
    #[default]
    Unknown,
}

impl Reachability {
    /// Whether this is `Online` — the only reading that lets a caller skip its
    /// offline handling.
    pub fn is_online(self) -> bool {
        self == Self::Online
    }

    /// The reading when it is one, and `None` when it is `Unknown`.
    ///
    /// The shape a poll wants: an unknown reading is not news, so it has no value
    /// to publish and the last known answer stands.
    pub fn known(self) -> Option<Self> {
        match self {
            Self::Online | Self::Offline => Some(self),
            Self::Unknown => None,
        }
    }
}

/// Where the "are we online" answer comes from.
///
/// Named for the probe it is, not for NetworkManager's `Connectivity` enum: those
/// two used to share the name `Connectivity`, so a file that needed both (a
/// transport check *and* the daemon's link state) had to alias one of them and
/// the next reader had to work out which. One trait so `tk-network` can replace
/// the probe with NetworkManager's own view later without a call site changing.
pub trait OnlineProbe: 'static {
    /// How reachable the outside world is right now.
    fn reachability(&self) -> Reachability;
}

/// A probe that reads the kernel's routing table.
pub struct RouteProbe;

impl OnlineProbe for RouteProbe {
    fn reachability(&self) -> Reachability {
        match std::fs::read_to_string("/proc/net/route") {
            Ok(table) => route_table_reachability(&table),
            // No `/proc` (not Linux, a sandbox) is "I cannot tell", never
            // "online": guessing one way disabled every offline path, guessing
            // the other reported a working machine as broken.
            Err(_) => Reachability::Unknown,
        }
    }
}

/// What one routing table says. Pure, so all three answers are a test rather
/// than a machine's network state.
///
/// A default route is destination `00000000` with the `RTF_UP` flag, on anything
/// but the loopback interface — loopback has a default route too on some setups,
/// and it reaches nothing but itself.
pub fn route_table_reachability(table: &str) -> Reachability {
    for line in table.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let interface = fields.next().unwrap_or_default();
        let destination = fields.next().unwrap_or_default();
        let _gateway = fields.next();
        let flags = fields.next().unwrap_or("0");
        let up = u32::from_str_radix(flags, 16)
            .map(|bits| bits & 1 == 1)
            .unwrap_or(false);
        if destination == "00000000" && up && interface != "lo" {
            return Reachability::Online;
        }
    }
    Reachability::Offline
}

/// Whether the machine is online, as a signal, re-probed on a slow tick.
///
/// Polled rather than watched: a network transition has no portable event
/// without a daemon, and two seconds of latency on "you are offline" is
/// invisible next to the request that would have failed anyway. A probe that
/// comes back `Unknown` is not published, so a table read that fails mid-flight
/// does not flap the value every tick.
pub fn use_online() -> Signal<Reachability> {
    let online = use_signal(Reachability::default());
    use_interval(2.0, move || {
        let Some(next) = RouteProbe.reachability().known() else {
            return;
        };
        if online.get() != next {
            online.set(next);
        }
    });
    online
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One `/proc/net/route` header, and a table with no default route.
    const NO_DEFAULT: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
";

    const WITH_DEFAULT: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
";

    #[test]
    fn a_table_with_no_default_route_is_offline() {
        assert_eq!(route_table_reachability(NO_DEFAULT), Reachability::Offline);
        assert_eq!(route_table_reachability("Iface\tDestination\n"), Reachability::Offline);
    }

    #[test]
    fn an_unreadable_route_table_is_unknown_not_online() {
        // The whole point of the third answer: a machine whose `/proc` cannot be
        // read is not "online". `Unknown` is what a caller can act on — it is
        // `is_online() == false`, so nothing suppresses its offline handling.
        assert!(!Reachability::Unknown.is_online());
        assert!(!Reachability::Offline.is_online());
        assert!(Reachability::Online.is_online());
        assert_eq!(Reachability::Unknown.known(), None);
        assert_eq!(Reachability::Offline.known(), Some(Reachability::Offline));

        // The file path answers `Unknown` when the read fails; `/proc/net/route`
        // cannot be made to fail here, so the mapping is asserted directly.
        let unreadable: Result<String, std::io::Error> =
            Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let answer = match unreadable {
            Ok(table) => route_table_reachability(&table),
            Err(_) => Reachability::Unknown,
        };
        assert_eq!(answer, Reachability::Unknown, "a failed read is not a route");
    }

    #[test]
    fn a_default_route_on_a_real_interface_is_online() {
        assert_eq!(route_table_reachability(WITH_DEFAULT), Reachability::Online);
        // A down default route is no route.
        let down = WITH_DEFAULT.replace("\t0003\t", "\t0002\t");
        assert_eq!(route_table_reachability(&down), Reachability::Offline);
        // And loopback's own default route reaches nothing.
        let loopback = WITH_DEFAULT.replace("eth0\t00000000", "lo\t00000000");
        assert_eq!(route_table_reachability(&loopback), Reachability::Offline);
    }
}
