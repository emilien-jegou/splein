// Responsibility: Hermetic tests for the MPRIS players head — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_media::MediaPlayers;
use std::cell::RefCell;
use std::rc::Rc;

fn detached_players() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, MediaPlayers) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let players = MediaPlayers::new(Rc::clone(&runtime));
    (runtime, ambient, players)
}

#[test]
fn players_appear_and_keep_their_state() {
    let (_rt, _ambient, players) = detached_players();
    players.handle(&[
        "org.mpris.MediaPlayer2.a".to_string(),
        "org.mpris.MediaPlayer2.b".to_string(),
    ]);
    assert_eq!(players.players().get().len(), 2);
    // The same listing is idempotent: no churn, no rebuild.
    players.handle(&[
        "org.mpris.MediaPlayer2.a".to_string(),
        "org.mpris.MediaPlayer2.b".to_string(),
    ]);
    assert_eq!(players.players().get().len(), 2);
}

#[test]
fn a_gone_bus_degrades_and_empties_the_head() {
    let (_rt, _ambient, players) = detached_players();
    players.handle(&["org.mpris.MediaPlayer2.a".to_string()]);
    players.handle(&[]);
    assert!(!players.availability().available().get());
    assert!(players.players().get().is_empty());
}

#[test]
fn a_reordered_listing_is_not_churn() {
    let (_rt, _ambient, players) = detached_players();
    players.handle(&[
        "org.mpris.MediaPlayer2.a".to_string(),
        "org.mpris.MediaPlayer2.b".to_string(),
    ]);
    let before: Vec<String> =
        players.players().get().iter().map(|p| p.name().to_string()).collect();
    // ListNames order is arbitrary; the same SET must keep the state.
    players.handle(&[
        "org.mpris.MediaPlayer2.b".to_string(),
        "org.mpris.MediaPlayer2.a".to_string(),
    ]);
    let after: Vec<String> =
        players.players().get().iter().map(|p| p.name().to_string()).collect();
    assert_eq!(after, before);
}

#[test]
fn a_failing_listing_keeps_the_players() {
    // The watcher skips a failed ListNames tick — it never becomes an empty
    // listing — so a hiccup leaves the head untouched (idempotent re-apply).
    let (_rt, _ambient, players) = detached_players();
    players.handle(&["org.mpris.MediaPlayer2.a".to_string()]);
    players.handle(&["org.mpris.MediaPlayer2.a".to_string()]);
    assert_eq!(players.players().get().len(), 1);
}

#[test]
fn a_vanished_player_takes_both_watches_with_it() {
    let (_rt, _ambient, players) = detached_players();
    players.handle(&["org.mpris.MediaPlayer2.a".to_string()]);
    // Hold only the stop flags: they read the group's flag without keeping the
    // group — or its collector — alive.
    let (player_watch, root_watch) = {
        let listed = players.players().get();
        let player = listed.first().expect("the player is listed");
        (player.group().stop(), player.root().stop())
    };
    assert!(!player_watch.is_stopped(), "a listed player is still watched");

    players.handle(&[]);
    assert!(
        player_watch.is_stopped(),
        "a player that left the listing stops its interface watch"
    );
    assert!(
        root_watch.is_stopped(),
        "and its root-interface watch, which used to be anybody's guess"
    );
}
