// Responsibility: Facade of riode-toolkit-media — MPRIS player hooks.

mod player;
mod players;
mod types;

pub use player::MprisPlayer;
pub use players::{MediaPlayers, MPRIS_PREFIX};
pub use types::{LoopStatus, PlaybackStatus, TrackMeta};

use riode_core::reactive::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

/// Every MPRIS player on the session bus as reactive state. With no session
/// bus the head is inert; events feed through [`MediaPlayers::handle`] only.
/// The players, as an MPRIS widget would read them:
///
/// ```rust,no_run
/// use riode_toolkit_media::use_media_players;
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let media = use_media_players(runtime);
///
/// for player in media.players().get() {
///     player.identity().get();
///     player.status().get();     // Playing / Paused / Stopped
/// }
/// ```
pub fn use_media_players(runtime: Rc<RefCell<ReactiveRuntime>>) -> MediaPlayers {
    match riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::Session) {
        Ok(conn) => {
            let players = MediaPlayers::attached(Rc::clone(&runtime), Some(conn));
            // The watcher polls ListNames on a backend thread; players are
            // built on arrival through the bridge pump.
            let (bridge, sender) = riode_toolkit_common::Bridge::channel();
            let apply = {
                let players = players.clone();
                move |names: &Vec<String>| players.handle(names)
            };
            bridge.on_event(apply);
            let lease =
                riode_toolkit_common::Subscription::new(&runtime, Rc::new(move || bridge.pump()));
            std::thread::Builder::new()
                .name("riode-mpris-watcher".into())
                .spawn(move || MediaPlayers::run_watcher(sender))
                .expect("spawn mpris watcher");
            players.with_lease(lease)
        }
        Err(_) => {
            let players = MediaPlayers::new(Rc::clone(&runtime));
            players.handle(&[]);
            players
        }
    }
}

/// One player's reactive group for a known bus name (manual testing).
pub fn player_group(
    runtime: Rc<RefCell<ReactiveRuntime>>,
    name: String,
) -> (MprisPlayer, riode_toolkit_dbus::PropertyGroup) {
    let group = riode_toolkit_dbus::PropertyGroup::detached(Rc::clone(&runtime));
    let root = riode_toolkit_dbus::PropertyGroup::detached(Rc::clone(&runtime));
    let player = MprisPlayer::new(runtime, name, group.clone(), root);
    (player, group)
}
