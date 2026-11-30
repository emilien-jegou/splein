// Responsibility: The router hook inside a real component scope — history, guards, layouts, links.

// The unit tests cover the stack and the guard arithmetic. These cover what a
// view actually does: navigate, get denied, confirm, and read a layout — with
// the handle built the way a component builds it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_router::{
    link_of, path_of, query_param, Guard, LinkError, Route, Router,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Test {
    Bar,
    Launcher { query: String },
    Settings { page: &'static str },
    Palette,
}

impl Route for Test {
    fn to_uri(&self) -> String {
        match self {
            Self::Bar => link_of(&["bar"]),
            Self::Launcher { query } => {
                format!("{}{}", link_of(&["launcher"]), format_query(query))
            }
            Self::Settings { page } => link_of(&["settings", page]),
            Self::Palette => link_of(&["palette"]),
        }
    }

    fn from_uri(uri: &str) -> Result<Self, LinkError> {
        let (path, query) = path_of(uri)?;
        match path {
            "bar" => Ok(Self::Bar),
            "palette" => Ok(Self::Palette),
            "launcher" => Ok(Self::Launcher {
                query: query_param(query, "query").unwrap_or_default().to_string(),
            }),
            other => match other.strip_prefix("settings/") {
                Some(page) => Ok(Self::Settings { page: known_page(page)? }),
                None => Err(LinkError::UnknownRoute(other.to_string())),
            },
        }
    }
}

fn format_query(query: &str) -> String {
    if query.is_empty() {
        String::new()
    } else {
        format!("?query={query}")
    }
}

fn known_page(page: &str) -> Result<&'static str, LinkError> {
    match page {
        "network" => Ok("network"),
        "display" => Ok("display"),
        other => Err(LinkError::BadParameter {
            name: "page",
            value: other.to_string(),
        }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Bar,
    Fullscreen,
}

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

fn router(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Router<Test> {
    let cx = Cx::new(Rc::clone(runtime));
    cx.enter_keyed("shell", || riode_toolkit_router::use_router(Test::Bar).call())
}

#[test]
fn push_back_and_forward_move_the_location() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    assert_eq!(nav.location_value(), Test::Bar);

    nav.push(Test::Settings { page: "network" });
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
    assert!(nav.can_go_back().get());
    assert_eq!(nav.depth().get(), 2);

    nav.back();
    assert_eq!(nav.location_value(), Test::Bar);
    assert!(!nav.can_go_back().get());
    assert!(nav.can_go_forward().get());

    nav.forward();
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
}

#[test]
fn navigating_to_where_you_are_is_not_a_navigation() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Bar);
    assert_eq!(nav.depth().get(), 1);

    nav.push(Test::Palette);
    nav.push(Test::Palette);
    assert_eq!(nav.depth().get(), 2);
}

#[test]
fn replace_overwrites_instead_of_growing_the_stack() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Settings { page: "network" });
    nav.replace(Test::Settings { page: "display" });
    assert_eq!(nav.depth().get(), 2);
    assert_eq!(nav.location_value(), Test::Settings { page: "display" });
}

#[test]
fn a_denied_navigation_leaves_the_location_untouched() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                if matches!(to, Test::Settings { .. }) {
                    Guard::Deny
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(nav.location_value(), Test::Bar);
    assert_eq!(nav.depth().get(), 1);
}

#[test]
fn a_confirm_parks_the_navigation_until_the_user_answers() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                if matches!(to, Test::Palette) {
                    Guard::Confirm(riode_toolkit_router::Confirm::new("Discard draft?"))
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    nav.push(Test::Palette);
    assert_eq!(nav.location_value(), Test::Bar);
    let pending = nav.pending().get().expect("a question is waiting");
    assert_eq!(pending.confirm.prompt, "Discard draft?");

    nav.resolve(false);
    assert_eq!(nav.location_value(), Test::Bar);
    assert!(nav.pending().get().is_none());

    nav.push(Test::Palette);
    nav.resolve(true);
    assert_eq!(nav.location_value(), Test::Palette);
}

#[test]
fn a_redirect_goes_somewhere_else_entirely() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| match to {
                Test::Settings { .. } => Guard::Redirect(Test::Launcher {
                    query: "settings".to_string(),
                }),
                _ => Guard::Allow,
            })
            .call()
    });

    nav.push(Test::Settings { page: "display" });
    assert_eq!(
        nav.location_value(),
        Test::Launcher {
            query: "settings".to_string()
        }
    );
}

#[test]
fn a_loader_warms_the_cache_before_the_route_becomes_current() {
    let (runtime, _ambient) = harness();
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .loader(move |route, _client| log.borrow_mut().push(route.to_uri()))
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(
        seen.borrow().as_slice(),
        &["riode://settings/network".to_string()]
    );
    // The loader ran for the destination, not for the route we left.
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
}

#[test]
fn the_layout_projection_only_changes_when_the_layout_does() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let shell = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .layout(|route| match route {
                Test::Settings { .. } | Test::Palette => Layout::Fullscreen,
                Test::Bar | Test::Launcher { .. } => Layout::Bar,
            })
            .call()
    });

    assert_eq!(shell.layout().get(), Layout::Bar);

    // A route change within the bar's layout keeps the bar's layout.
    shell.router().push(Test::Launcher {
        query: "firefox".to_string(),
    });
    assert_eq!(shell.layout().get(), Layout::Bar);
    assert_eq!(shell.child().get(), Test::Launcher {
        query: "firefox".to_string()
    });

    shell
        .router()
        .push(Test::Settings { page: "network" });
    assert_eq!(shell.layout().get(), Layout::Fullscreen);
}

#[test]
fn a_deep_link_navigates_and_a_bad_one_is_an_error() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push_uri("riode://launcher?query=firefox")
        .expect("a well-formed link");
    assert_eq!(
        nav.location_value(),
        Test::Launcher {
            query: "firefox".to_string()
        }
    );

    let refused = nav.push_uri("riode://settings/bogus");
    assert!(matches!(
        refused,
        Err(LinkError::BadParameter { name: "page", .. })
    ));
    // The location did not move on a bad link: a shortcut that does not parse
    // is reported, not swallowed into the bar.
    assert_eq!(
        nav.location_value(),
        Test::Launcher {
            query: "firefox".to_string()
        }
    );

    assert!(matches!(
        nav.push_uri("https://example.com"),
        Err(LinkError::Scheme(_))
    ));
}

#[test]
fn an_overlay_is_a_stack_entry_so_back_closes_it() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Palette);
    assert_eq!(nav.location_value(), Test::Palette);
    nav.back();
    assert_eq!(nav.location_value(), Test::Bar);
}

#[test]
fn restoring_rebases_the_stack() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Palette);
    nav.push(Test::Settings { page: "display" });
    nav.restore(Test::Settings { page: "network" });

    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
    // A restored location has no history the process could reconstruct.
    assert_eq!(nav.depth().get(), 1);
    assert!(!nav.can_go_back().get());
}
