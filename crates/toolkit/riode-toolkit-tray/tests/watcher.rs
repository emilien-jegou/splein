// Responsibility: Hermetic tests for the fallback watcher's bookkeeping — no engine, no bus.

use riode_toolkit_tray::WatcherState;

#[test]
fn qualification_handles_the_spec_holes() {
    assert_eq!(
        WatcherState::qualify(":1.42", "/StatusNotifierItem"),
        ":1.42/StatusNotifierItem"
    );
    assert_eq!(
        WatcherState::qualify(":1.42", "org.kde.StatusNotifierItem-42-1"),
        "org.kde.StatusNotifierItem-42-1/StatusNotifierItem"
    );
    assert_eq!(
        WatcherState::qualify(":1.42", "app.test/MenuBar"),
        "app.test/MenuBar"
    );
}

#[test]
fn registration_deduplicates() {
    let mut state = WatcherState::default();
    assert!(state.register_item("a/Item".into()));
    assert!(!state.register_item("a/Item".into()));
    assert!(state.register_host("host".into()));
    assert!(!state.register_host("host".into()));
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.hosts.len(), 1);
}

#[test]
fn reaping_removes_only_the_dead_owner() {
    let mut state = WatcherState {
        items: vec![
            ":1.42/StatusNotifierItem".into(),
            "org.kde.StatusNotifierItem-7-1/StatusNotifierItem".into(),
        ],
        hosts: vec![":1.99".into()],
    };
    let (items, was_host) = state.remove_for_owner(":1.42");
    assert_eq!(items, vec![":1.42/StatusNotifierItem".to_string()]);
    assert!(!was_host);
    // a name that is a PREFIX of another must not reap it
    let _ = state.remove_for_owner("org.kde.StatusNotifierItem-7");
    assert_eq!(state.items.len(), 1);
    let (_, was_host) = state.remove_for_owner(":1.99");
    assert!(was_host);
}
