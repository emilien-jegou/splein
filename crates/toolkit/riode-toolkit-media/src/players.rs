// Responsibility: MPRIS player discovery — session-bus name polling, players as state.

use crate::player::MprisPlayer;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::{Availability, Cancel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use tracing::instrument;

/// The MPRIS players head. Built detached (tests); `use_media_players`
/// attaches the session connection and the name watcher.
#[derive(Clone)]
pub struct MediaPlayers {
    players: Signal<Vec<MprisPlayer>>,
    availability: Availability,
    /// The live session bus, when there is one: player groups subscribe
    /// through it; `None` keeps every group detached (tests, no bus).
    conn: Option<riode_toolkit_dbus::DBusConnection>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

/// The bus-name prefix every MPRIS player carries.
pub const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";

impl MediaPlayers {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: no players. Tests feed name lists through [`MediaPlayers::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self::attached(runtime, None)
    }

    /// The head over a live (or absent) session bus.
    pub fn attached(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        conn: Option<riode_toolkit_dbus::DBusConnection>,
    ) -> Self {
        Self {
            _lease: None,
            players: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(Rc::clone(&runtime)),
            conn,
        }
    }

    /// Every player on the session bus, as of the last listing.
    pub fn players(&self) -> Signal<Vec<MprisPlayer>> {
        self.players
    }

    /// Whether the MPRIS name watch is alive.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one listing. Diffing is by bus name AS A SET (ListNames order
    /// is arbitrary): existing players keep their state, vanished ones leave,
    /// new ones get a fresh group.
    pub fn handle(&self, names: &[String]) {
        let listed: HashSet<String> = names.iter().cloned().collect();
        let known: HashSet<String> = self
            .players
            .get()
            .iter()
            .map(|player| player.name().to_string())
            .collect();
        if listed == known {
            return;
        }
        let runtime = self.availability_runtime();
        let players: Vec<MprisPlayer> = names
            .iter()
            .map(|name| {
                self.players
                    .get()
                    .iter()
                    .find(|player| player.name() == name)
                    .cloned()
                    .unwrap_or_else(|| {
                        let (group, root) = self.fresh_groups(Rc::clone(&runtime), name);
                        MprisPlayer::builder()
                            .runtime(Rc::clone(&runtime))
                            .name(name.clone())
                            .group(group)
                            .root(root)
                            .build()
                    })
            })
            .collect();
        self.players.set(players);
    }

    /// A new player's property groups: subscribed to the player's two MPRIS
    /// interfaces over the session bus, or detached without one.
    fn fresh_groups(
        &self,
        runtime: Rc<RefCell<ReactiveRuntime>>,
        name: &str,
    ) -> (
        riode_toolkit_dbus::PropertyGroup,
        riode_toolkit_dbus::PropertyGroup,
    ) {
        match &self.conn {
            Some(conn) => (
                riode_toolkit_dbus::PropertyGroup::subscribe_conn(
                    Rc::clone(&runtime),
                    conn,
                    riode_toolkit_dbus::DBusObject::new(name, crate::wire::PLAYER_PATH)
                        .interface(crate::wire::PLAYER_INTERFACE),
                ),
                riode_toolkit_dbus::PropertyGroup::subscribe_conn(
                    runtime,
                    conn,
                    riode_toolkit_dbus::DBusObject::new(name, crate::wire::PLAYER_PATH)
                        .interface(crate::wire::ROOT_INTERFACE),
                ),
            ),
            None => (
                riode_toolkit_dbus::PropertyGroup::detached(Rc::clone(&runtime)),
                riode_toolkit_dbus::PropertyGroup::detached(runtime),
            ),
        }
    }

    /// One listing of the session bus's MPRIS names, run on a backend thread.
    /// A 2-second poll catches players appearing and vanishing; the diff lands
    /// through the bridge. (NameOwnerChanged would be event-driven; polling is
    /// the v1 — the contract is identical.)
    /// How often the MPRIS name list is re-read.
    pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

    /// The discovery loop: one `ListNames` per tick, marshalled through the
    /// bridge. Ends when the head that owns it is dropped.
    #[instrument(skip_all, fields(service = "mpris"))]
    pub fn run_watcher(sender: riode_toolkit_common::BridgeSender<Vec<String>>, cancel: Cancel) {
        let mut known: HashSet<String> = HashSet::new();
        let waiter = cancel.waiter();
        loop {
            // A failed listing is no data, not an empty bus: skip the tick
            // and keep the players (one hiccup must not wipe the state).
            let Some(names) = list_players() else {
                if waiter.wait(Self::POLL_INTERVAL) {
                    return;
                }
                continue;
            };
            let listed: HashSet<String> = names.iter().cloned().collect();
            if listed != known {
                known = names.iter().cloned().collect();
                sender.emit(names);
            }
            if waiter.wait(Self::POLL_INTERVAL) {
                return;
            }
        }
    }

    fn availability_runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.players.runtime()
    }
}

fn list_players() -> Option<Vec<String>> {
    let conn = zbus::blocking::connection::Connection::session().ok()?;
    let proxy = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .ok()?;
    let names: zbus::Result<Vec<String>> = proxy.call("ListNames", &());
    let mut names = names.ok()?;
    names.retain(|name| name.starts_with(MPRIS_PREFIX));
    Some(names)
}
