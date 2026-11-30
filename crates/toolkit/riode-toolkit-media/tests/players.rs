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
