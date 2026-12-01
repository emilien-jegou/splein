// Responsibility: An MPRIS player as typed reactive state over a property group.

use crate::types::{LoopStatus, PlaybackStatus, TrackMeta};
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::PropertyGroup;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

/// The object path MPRIS players serve.
pub(crate) const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
/// The player control interface (playback state, verbs).
pub(crate) const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
/// The root interface (Identity, DesktopEntry).
pub(crate) const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";

/// An MPRIS player (one `org.mpris.MediaPlayer2.*` name) as reactive state.
/// Accessors are `Computed`s over the property group; commands run as
/// one-shot calls — the confirmed state arrives through the property updates.
#[derive(Clone)]
pub struct MprisPlayer {
    /// The bus name — identity (`org.mpris.MediaPlayer2.spotify`).
    name: String,
    group: PropertyGroup,
    /// The root `org.mpris.MediaPlayer2` interface (Identity, DesktopEntry).
    root: PropertyGroup,
    volume: Computed<f64>,
    status: Computed<PlaybackStatus>,
    loop_status: Computed<LoopStatus>,
    metadata: Computed<TrackMeta>,
    position: Computed<Option<Duration>>,
    availability: Availability,
}

/// The xesam metadata of one track, missing keys staying `None` (players lie
/// about which xesam keys they fill — never assume).
fn track_meta(map: &HashMap<String, zbus::zvariant::OwnedValue>) -> TrackMeta {
    let text = |key: &str| {
        map.get(key)
            .and_then(|value| <String>::try_from(value.clone()).ok())
    };
    // xesam:artist is an ARRAY of strings on the wire; a lone string is the
    // common players' shortcut — accept both.
    let artist = map.get("xesam:artist").and_then(|value| {
        if let Ok(artists) = <Vec<String>>::try_from(value.clone()) {
            Some(artists.join(", "))
        } else {
            text("xesam:artist")
        }
    });
    // mpris:trackid is an object path (`o`) on the wire; some players send a
    // plain string instead — accept both.
    let track_id = map.get("mpris:trackid").and_then(|value| {
        <zbus::zvariant::OwnedObjectPath>::try_from(value.clone())
            .map(|path| path.to_string())
            .or_else(|_| <String>::try_from(value.clone()))
            .ok()
    });
    let length = map.get("mpris:length").and_then(|value| <i64>::try_from(value.clone()).ok());
    TrackMeta {
        title: text("xesam:title"),
        artist,
        album: text("xesam:album"),
        length: length.map(|micros| Duration::from_micros(micros.max(0) as u64)),
        art_url: text("mpris:artUrl"),
        track_id,
    }
}

fn mapped<W, T>(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    group: &PropertyGroup,
    name: &str,
    convert: impl Fn(W) -> T + 'static,
) -> Computed<T>
where
    W: TryFrom<zbus::zvariant::OwnedValue> + Clone + Default + 'static,
    T: Clone + Default + 'static,
    W::Error: std::fmt::Debug,
{
    let group = group.clone();
    let name = name.to_string();
    let convert = Rc::new(convert);
    Computed::new(Rc::clone(runtime), move || {
        group
            .get::<W>(&name)
            .map(|wire| (convert.clone())(wire))
            .unwrap_or_default()
    })
}

impl MprisPlayer {
    /// A player handle over one MPRIS bus name. Not constructed directly; see [`MediaPlayers`].
    pub fn new(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        name: String,
        group: PropertyGroup,
        root: PropertyGroup,
    ) -> Self {
        let metadata_group = group.clone();
        let metadata = Computed::new(Rc::clone(&runtime), move || {
            metadata_group
                .properties()
                .get()
                .map(|map| track_meta(&map))
                .unwrap_or_default()
        });
        Self {
            name,
            group: group.clone(),
            root: root.clone(),
            volume: mapped(&runtime, &group, "Volume", |volume: f64| volume.clamp(0.0, 1.0)),
            status: mapped(&runtime, &group, "PlaybackStatus", |wire: String| PlaybackStatus::from_wire(&wire)),
            loop_status: mapped(&runtime, &group, "LoopStatus", |wire: String| LoopStatus::from_wire(&wire)),
            metadata,
            position: mapped(&runtime, &group, "Position", |micros: i64| {
                if micros >= 0 {
                    Some(Duration::from_micros(micros as u64))
                } else {
                    None
                }
            }),
            availability: group.availability(),
        }
    }

    /// The bus name — identity (`org.mpris.MediaPlayer2.spotify`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The player's own name ("Spotify", "mpv").
    pub fn identity(&self) -> Computed<String> {
        self.root_string("Identity")
    }

    /// The desktop entry, for icon lookups.
    pub fn desktop_entry(&self) -> Computed<String> {
        self.root_string("DesktopEntry")
    }

    /// The playback status.
    pub fn status(&self) -> Computed<PlaybackStatus> {
        self.status.clone()    }

    /// The loop status (none / track / playlist).
    pub fn loop_status(&self) -> Computed<LoopStatus> {
        self.loop_status.clone()    }

    /// Whether shuffle is on.
    pub fn shuffle(&self) -> Computed<bool> {
        self.flag("Shuffle")
    }

    /// Volume 0.0..1.0.
    pub fn volume(&self) -> Computed<f64> {
        self.volume.clone()    }

    /// The current track's metadata.
    pub fn metadata(&self) -> Computed<TrackMeta> {
        self.metadata.clone()    }

    /// Playback position; `None` before the player reports one. (Position
    /// interpolation between updates is a follow-up — quickshell interpolates
    /// on a timer; the signal IS the state here.)
    pub fn position(&self) -> Computed<Option<Duration>> {
        self.position.clone()    }

    /// Whether the player accepts commands at all.
    pub fn can_control(&self) -> Computed<bool> {
        self.flag("CanControl")
    }

    /// Whether the player can currently play.
    pub fn can_play(&self) -> Computed<bool> {
        self.flag("CanPlay")
    }

    /// Whether the player can currently pause.
    pub fn can_pause(&self) -> Computed<bool> {
        self.flag("CanPause")
    }

    /// Whether seeking within the track is supported.
    pub fn can_seek(&self) -> Computed<bool> {
        self.flag("CanSeek")
    }

    /// Whether the player can skip to the next track.
    pub fn can_go_next(&self) -> Computed<bool> {
        self.flag("CanGoNext")
    }

    /// Whether the player can skip to the previous track.
    pub fn can_go_previous(&self) -> Computed<bool> {
        self.flag("CanGoPrevious")
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// The raw property group (custom properties, tests).
    pub fn group(&self) -> &PropertyGroup {
        &self.group
    }

    /// Resumes playback (no-op when the player forbids control).
    pub fn play(&self) {
        self.call("Play");
    }

    /// Pauses playback (no-op when the player forbids control).
    pub fn pause(&self) {
        self.call("Pause");
    }

    /// Toggles between playing and paused.
    pub fn toggle(&self) {
        self.call("PlayPause");
    }

    /// Skips to the next track.
    pub fn next(&self) {
        self.call("Next");
    }

    /// Skips to the previous track.
    pub fn previous(&self) {
        self.call("Previous");
    }

    /// Volume 0.0..1.0; confirmed through the property update.
    pub fn set_volume(&self, volume: f64) {
        let volume = volume.clamp(0.0, 1.0);
        let name = self.name.clone();
        std::thread::spawn(move || {
            with_properties_proxy(&name, move |proxy| {
                let call: zbus::Result<()> = proxy.call(
                    "Set",
                    &(
                        "org.mpris.MediaPlayer2.Player",
                        "Volume",
                        zbus::zvariant::Value::from(volume),
                    ),
                );
                if let Err(error) = call {
                    tracing::warn!(target: "riode::toolkit", "set volume: {error}");
                }
            });
        });
    }

    fn root_string(&self, name: &'static str) -> Computed<String> {
        let root = self.root.clone();
        Computed::new(self.root.properties().runtime(), move || {
            root.get::<String>(name).unwrap_or_default()
        })
    }

    fn flag(&self, flag: &'static str) -> Computed<bool> {
        let group = self.group.clone();
        Computed::new(self.group.properties().runtime(), move || {
            group.get::<bool>(flag).unwrap_or(false)
        })
    }

    fn call(&self, method: &'static str) {
        let name = self.name.clone();
        std::thread::spawn(move || {
            with_player(&name, move |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                    tracing::warn!(target: "riode::toolkit", "{method}: {error}");
                }
            });
        });
    }
}

/// Runs `job` with a player proxy on its own thread; the connection outlives
/// the proxy inside this scope.
fn with_player(name: &str, job: impl FnOnce(&zbus::blocking::Proxy) + Send + 'static) {
    let Ok(conn) = zbus::blocking::connection::Connection::session() else {
        tracing::warn!(target: "riode::toolkit", "{name}: no session bus");
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &conn,
        name,
        "/org/mpris/MediaPlayer2",
        "org.mpris.MediaPlayer2.Player",
    ) else {
        tracing::warn!(target: "riode::toolkit", "{name}: no player proxy");
        return;
    };
    job(&proxy);
}

/// Runs `job` with a `org.freedesktop.DBus.Properties` proxy on its own
/// thread — property *writes* (`Set`) live there, not on the player
/// interface; the connection outlives the proxy inside this scope.
fn with_properties_proxy(name: &str, job: impl FnOnce(&zbus::blocking::Proxy) + Send + 'static) {
    let Ok(conn) = zbus::blocking::connection::Connection::session() else {
        tracing::warn!(target: "riode::toolkit", "{name}: no session bus");
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &conn,
        name,
        "/org/mpris/MediaPlayer2",
        "org.freedesktop.DBus.Properties",
    ) else {
        tracing::warn!(target: "riode::toolkit", "{name}: no properties proxy");
        return;
    };
    job(&proxy);
}
