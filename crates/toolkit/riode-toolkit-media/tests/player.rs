// Responsibility: Hermetic tests for the MPRIS player view — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{PropertyEvent, PropertyGroup};
use riode_toolkit_media::{LoopStatus, MprisPlayer, PlaybackStatus};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedValue, Value};

fn player_with(entries: &[(&str, Value)]) -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, MprisPlayer) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let group = PropertyGroup::detached(Rc::clone(&runtime));
    group.handle(&PropertyEvent::Sync(map(entries)));
    let player = MprisPlayer::new(Rc::clone(&runtime), "org.mpris.test".into(), group);
    (runtime, ambient, player)
}

fn map(entries: &[(&str, Value)]) -> HashMap<String, OwnedValue> {
    entries
        .iter()
        .map(|(name, value)| (name.to_string(), value.try_to_owned().expect("owned")))
        .collect()
}

#[test]
fn playback_status_and_loop_status_map_from_wire() {
    let (_rt, _ambient, player) =
        player_with(&[("PlaybackStatus", Value::from("Playing")), ("LoopStatus", Value::from("Track"))]);
    assert_eq!(player.status().get(), PlaybackStatus::Playing);
    assert_eq!(player.loop_status().get(), LoopStatus::Track);
}

#[test]
fn missing_players_read_as_documented_fallbacks() {
    let (_rt, _ambient, player) = player_with(&[]);
    assert_eq!(player.status().get(), PlaybackStatus::Paused);
    assert_eq!(player.volume().get(), 0.0);
    assert_eq!(player.identity().get(), "");
    assert_eq!(player.position().get(), None);
    // Capability flags read false when the player omits them (players lie).
    assert!(!player.can_seek().get());
}

#[test]
fn metadata_reads_xesam_keys_and_converts_length() {
    let (_rt, _ambient, player) = player_with(&[
        ("xesam:title", Value::from("Song")),
        ("xesam:artist", Value::from("Artist")),
        ("mpris:length", Value::from(180_000_000i64)),
        ("mpris:trackid", Value::from("/org/mpris/test/1")),
    ]);
    let meta = player.metadata().get();
    assert_eq!(meta.title.as_deref(), Some("Song"));
    assert_eq!(meta.artist.as_deref(), Some("Artist"));
    assert_eq!(meta.length, Some(std::time::Duration::from_secs(180)));
    assert_eq!(meta.album, None);
    assert!(meta.track_id.is_some());
}

#[test]
fn volume_clamps_to_the_unit_range() {
    let (_rt, _ambient, player) = player_with(&[("Volume", Value::from(1.5))]);
    assert_eq!(player.volume().get(), 1.0);
}

#[test]
fn a_change_lands_through_the_views() {
    let (_rt, _ambient, player) =
        player_with(&[("PlaybackStatus", Value::from("Paused")), ("Volume", Value::from(0.2))]);
    player.group().handle(&PropertyEvent::Changed(map(&[
        ("PlaybackStatus", Value::from("Playing")),
        ("Volume", Value::from(0.4)),
    ])));
    assert_eq!(player.status().get(), PlaybackStatus::Playing);
    assert_eq!(player.volume().get(), 0.4);
}
