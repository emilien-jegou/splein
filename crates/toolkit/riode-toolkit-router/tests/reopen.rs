// Responsibility: That a location survives a relaunch through a session scope, and that a route this build
// no longer understands starts the app at its root instead of failing.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::Runtime;
use riode_toolkit_router::{link_of, path_of, use_router, LinkError, Route};
use riode_toolkit_store::{Scope, Storage};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    Bar,
    Settings { page: &'static str },
}

impl Route for Screen {
    fn to_uri(&self) -> String {
        match self {
            Self::Bar => link_of(&["bar"]),
            Self::Settings { page } => link_of(&["settings", page]),
        }
    }

    fn from_uri(uri: &str) -> Result<Self, LinkError> {
        let (path, _query) = path_of(uri)?;
        let mut segments = path.split('/');
        match segments.next() {
            Some("bar") => Ok(Self::Bar),
            Some("settings") => Ok(Self::Settings { page: "network" }),
            // Every other page is gone in this build: the restore has to cope with a route it cannot
            // rebuild, which is what an enum change looks like on disk.
            other => Err(LinkError::UnknownRoute(other.unwrap_or_default().to_string())),
        }
    }
}

fn unique_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riode-router-reopen-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..200 {
        riode_toolkit_common::pump_all(runtime);
        riode_core::reactive::pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_location_survives_a_relaunch_through_the_session_scope() {
    let dir = unique_dir("session");

    // First launch: the user navigates to a sub-page, and it is written behind them.
    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Session);
        let nav = cx.enter_keyed("shell", || {
            let nav = use_router(Screen::Bar).call();
            nav.reopen_with(Rc::clone(&store));
            nav
        });
        nav.push(Screen::Settings { page: "network" });
        settle(&runtime, || nav.location_value() == Screen::Settings { page: "network" });
        // The write is the effect's, so it lands on a frame after the navigation: wait for it rather than
        // racing it, or the second launch opens an empty store.
        settle(&runtime, || store.flush() > 0);
        store.flush();
    }

    // Second launch: the root is `Bar`, and the store puts the user back where they were.
    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Session);
        let nav = cx.enter_keyed("shell", || {
            let nav = use_router(Screen::Bar).call();
            nav.reopen_with(Rc::clone(&store));
            nav
        });
        assert_eq!(
            nav.location_value(),
            Screen::Settings { page: "network" },
            "the location on disk is the one that opens"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_persisted_location_this_build_cannot_parse_starts_at_the_root() {
    let dir = unique_dir("unknown");
    let store = Storage::at(dir.clone(), Scope::Session);
    // What an older build left behind: a page that no longer exists.
    store.write_json(
        riode_toolkit_router::LOCATION_KEY,
        &"riode://retired/page".to_string(),
    );
    store.flush();

    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        let nav = use_router(Screen::Bar).call();
        nav.reopen_with(Rc::clone(&store));
        nav
    });

    assert_eq!(
        nav.location_value(),
        Screen::Bar,
        "an unparseable location is not a failure at launch"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
