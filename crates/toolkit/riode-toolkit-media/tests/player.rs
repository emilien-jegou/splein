// Responsibility: Hermetic tests for the MPRIS player view — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{PropertyEvent, PropertyGroup};
use riode_toolkit_media::{LoopStatus, MprisPlayer, PlaybackStatus};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedValue, Value};

fn player_with(
    entries: &[(&str, Value)],
) -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, MprisPlayer) {
    player_with_root(entries, &[])
}

/// The same, with entries for the root `org.mpris.MediaPlayer2` interface.
fn player_with_root(
    player_entries: &[(&str, Value)],
    root_entries: &[(&str, Value)],
) -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, MprisPlayer) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let group = PropertyGroup::detached(Rc::clone(&runtime));
    group.handle(&PropertyEvent::Sync(map(player_entries)));
    let root = PropertyGroup::detached(Rc::clone(&runtime));
    root.handle(&PropertyEvent::Sync(map(root_entries)));
    let player = MprisPlayer::builder()
        .runtime(Rc::clone(&runtime))
        .name("org.mpris.test".into())
        .group(group)
        .root(root)
        .build();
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
    let (_rt, _ambient, player) = player_with(&[
        ("PlaybackStatus", Value::from("Playing")),
        ("LoopStatus", Value::from("Track")),
    ]);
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
    let (_rt, _ambient, player) = player_with(&[
        ("PlaybackStatus", Value::from("Paused")),
        ("Volume", Value::from(0.2)),
    ]);
    player.group().handle(&PropertyEvent::Changed(map(&[
        ("PlaybackStatus", Value::from("Playing")),
        ("Volume", Value::from(0.4)),
    ])));
    assert_eq!(player.status().get(), PlaybackStatus::Playing);
    assert_eq!(player.volume().get(), 0.4);
}

#[test]
fn artist_reads_the_wire_string_array() {
    let (_rt, _ambient, player) =
        player_with(&[("xesam:artist", Value::from(vec!["Alpha", "Beta"]))]);
    let meta = player.metadata().get();
    assert_eq!(meta.artist.as_deref(), Some("Alpha, Beta"));
}

#[test]
fn artist_accepts_a_lone_string_too() {
    let (_rt, _ambient, player) = player_with(&[("xesam:artist", Value::from("Solo"))]);
    assert_eq!(player.metadata().get().artist.as_deref(), Some("Solo"));
}

#[test]
fn track_id_reads_the_object_path_wire_shape() {
    let path = zbus::zvariant::ObjectPath::try_from("/org/mpris/test/track/1").expect("path");
    let (_rt, _ambient, player) = player_with(&[("mpris:trackid", Value::ObjectPath(path))]);
    assert_eq!(
        player.metadata().get().track_id.as_deref(),
        Some("/org/mpris/test/track/1")
    );
}

#[test]
fn identity_reads_the_root_interface() {
    let (_rt, _ambient, player) =
        player_with_root(&[], &[("Identity", Value::from("Test Player"))]);
    assert_eq!(player.identity().get(), "Test Player");
}

#[test]
fn a_volume_drag_submits_one_coalesced_job() {
    use riode_toolkit_common::{executor_of, set_executor, Executor};
    use std::sync::mpsc;

    let (runtime, _ambient, player) = player_with(&[]);
    // One worker, a deep queue: the count of jobs the executor holds is the
    // count of submissions, so the assertion is about the drag itself.
    set_executor(&runtime, Executor::new(1, 64));
    let executor = executor_of(&runtime);
    let (release, gated) = mpsc::channel::<()>();
    let (started, running) = mpsc::channel::<()>();
    executor
        .submit(move || {
            started.send(()).ok();
            gated.recv().ok();
        })
        .expect("the worker takes the gate");
    running.recv().expect("the worker is gated");
    assert_eq!(
        executor.handle().pending(),
        1,
        "only the gate is in the pool"
    );

    // A hundred values during one gesture: last-write-wins, one job.
    for step in 0..100 {
        player.set_volume(f64::from(step) / 100.0);
    }
    assert_eq!(
        executor.handle().pending(),
        2,
        "a drag is one job, not one per pixel"
    );
    release.send(()).ok();
}
