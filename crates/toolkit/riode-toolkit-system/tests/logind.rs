// Responsibility: Hermetic tests for the logind head — no engine, no system bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_system::{Logind, LogindEvent, SessionState};
use std::cell::RefCell;
use std::rc::Rc;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn initial_sessions_land_as_session_views() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let logind = Logind::new(rt);
    logind.handle(&LogindEvent::InitialSessions(vec![
        ("2".into(), "/org/freedesktop/login1/session/_32".into()),
        ("auto-x".into(), "/org/freedesktop/login1/session/c1".into()),
    ]));
    assert_eq!(logind.addresses().get().len(), 2);
    assert_eq!(logind.sessions().get().len(), 2);
    // duplicate id — ignore
    logind.handle(&LogindEvent::InitialSessions(vec![(
        "2".into(),
        "/org/freedesktop/login1/session/_32".into(),
    )]));
    assert_eq!(logind.sessions().get().len(), 2);
}

#[test]
fn a_removed_session_drops_everywhere() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let logind = Logind::new(rt);
    logind.handle(&LogindEvent::InitialSessions(vec![(
        "2".into(),
        "/org/freedesktop/login1/session/_32".into(),
    )]));
    logind.handle(&LogindEvent::SessionRemoved(
        "2".into(),
        "/org/freedesktop/login1/session/_32".into(),
    ));
    assert!(logind.sessions().get().is_empty());
    assert!(logind.addresses().get().is_empty());
}

#[test]
fn prepare_for_sleep_tracks_the_sleeping_flag() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let logind = Logind::new(rt);
    assert!(!logind.sleeping().get());
    logind.handle(&LogindEvent::PrepareForSleep(true));
    assert!(logind.sleeping().get());
    logind.handle(&LogindEvent::PrepareForSleep(false));
    assert!(!logind.sleeping().get());
}

#[test]
fn gone_degrades() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let logind = Logind::new(rt);
    logind.handle(&LogindEvent::InitialSessions(vec![(
        "2".into(),
        "/org/freedesktop/login1/session/_32".into(),
    )]));
    logind.handle(&LogindEvent::Gone);
    assert!(logind.sessions().get().is_empty());
    assert!(!logind.availability().available().get());
}

#[test]
fn a_session_view_reads_its_properties() {
    use riode_toolkit_dbus::{PropertyEvent, PropertyGroup};
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let group = PropertyGroup::detached(Rc::clone(&rt));
    let session = riode_toolkit_system::LoginSession::new(
        Rc::clone(&rt),
        group.clone(),
        "2".into(),
        "/org/freedesktop/login1/session/_32".into(),
    );
    let mut map = HashMap::new();
    let owned = |value: Value| -> OwnedValue { value.try_to_owned().expect("owned") };
    map.insert("Active".to_string(), owned(Value::from(true)));
    map.insert("State".to_string(), owned(Value::from("active")));
    map.insert("LockedHint".to_string(), owned(Value::from(false)));
    session.group().handle(&PropertyEvent::Sync(map));
    assert!(session.active().get());
    assert_eq!(session.state().get(), SessionState::Active);
    assert!(!session.locked().get());
    assert_eq!(session.id(), "2");
    assert_eq!(session.path(), "/org/freedesktop/login1/session/_32");
}
