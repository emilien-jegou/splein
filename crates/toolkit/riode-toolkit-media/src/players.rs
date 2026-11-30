// Responsibility: MPRIS player discovery — session-bus name polling, players as state.

use crate::player::MprisPlayer;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;
use tracing::instrument;

/// The MPRIS players head. Built detached (tests); `use_media_players`
/// attaches the name watcher.
#[derive(Clone)]
pub struct MediaPlayers {
    players: Signal<Vec<MprisPlayer>>,
    availability: Availability,
}

/// The bus-name prefix every MPRIS player carries.
pub const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";

impl MediaPlayers {
    /// The detached head: no players. Tests feed name lists through [`MediaPlayers::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            players: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(Rc::clone(&runtime)),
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

    /// Applies one listing. Diffing is by bus name: existing players keep
    /// their state, vanished ones leave, new ones get a fresh group.
    pub fn handle(&self, names: &[String]) {
        let known: Vec<String> =
            self.players.get().iter().map(|player| player.name().to_string()).collect();
        if names == known {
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
                        let group = riode_toolkit_dbus::PropertyGroup::detached(Rc::clone(&runtime));
                        MprisPlayer::new(Rc::clone(&runtime), name.clone(), group)
                    })
            })
            .collect();
        self.players.set(players);
    }

    /// One listing of the session bus's MPRIS names, run on a backend thread.
    /// A 2-second poll catches players appearing and vanishing; the diff lands
    /// through the bridge. (NameOwnerChanged would be event-driven; polling is
    /// the v1 — the contract is identical.)
    #[instrument(skip_all, fields(service = "mpris"))]
    pub fn run_watcher(&self, sender: riode_toolkit_common::BridgeSender<Vec<String>>) {
        let mut known: HashSet<String> = HashSet::new();
        loop {
            let names = list_players().unwrap_or_default();
            let listed: HashSet<String> = names.iter().cloned().collect();
            if listed != known {
                known = names.iter().cloned().collect();
                sender.emit(names);
            }
            std::thread::sleep(Duration::from_secs(2));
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
