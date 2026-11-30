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

/// An MPRIS player (one `org.mpris.MediaPlayer2.*` name) as reactive state.
/// Accessors are `Computed`s over the property group; commands run as
/// one-shot calls — the confirmed state arrives through the property updates.
#[derive(Clone)]
pub struct MprisPlayer {
    /// The bus name — identity (`org.mpris.MediaPlayer2.spotify`).
    name: String,
    group: PropertyGroup,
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
    let length = map.get("mpris:length").and_then(|value| <i64>::try_from(value.clone()).ok());
    TrackMeta {
        title: text("xesam:title"),
        artist: text("xesam:artist"),
        album: text("xesam:album"),
        length: length.map(|micros| Duration::from_micros(micros.max(0) as u64)),
        art_url: text("mpris:artUrl"),
        track_id: text("mpris:trackid"),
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
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>, name: String, group: PropertyGroup) -> Self {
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
        self.string_property("Identity")
    }

    /// The desktop entry, for icon lookups.
    pub fn desktop_entry(&self) -> Computed<String> {
        self.string_property("DesktopEntry")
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

    /// The value as reactive state: `bool`.
    pub fn can_play(&self) -> Computed<bool> {
        self.flag("CanPlay")
    }

    /// The value as reactive state: `bool`.
    pub fn can_pause(&self) -> Computed<bool> {
        self.flag("CanPause")
    }

    /// The value as reactive state: `bool`.
    pub fn can_seek(&self) -> Computed<bool> {
        self.flag("CanSeek")
    }

    /// The value as reactive state: `bool`.
    pub fn can_go_next(&self) -> Computed<bool> {
        self.flag("CanGoNext")
    }

    /// The value as reactive state: `bool`.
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
            with_player(&name, move |proxy| {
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

    fn flag(&self, flag: &'static str) -> Computed<bool> {
        let group = self.group.clone();
        Computed::new(self.group.properties().runtime(), move || {
            group.get::<bool>(flag).unwrap_or(false)
        })
    }

    fn string_property(&self, name: &'static str) -> Computed<String> {
        let group = self.group.clone();
        Computed::new(self.group.properties().runtime(), move || {
            group.get::<String>(name).unwrap_or_default()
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
