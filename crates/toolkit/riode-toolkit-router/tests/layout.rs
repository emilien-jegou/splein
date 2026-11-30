// Responsibility: The router hook inside a real component scope — layouts, links, overlays.

// The second half of the hook's behaviour: what a shell reads to decide which
// chrome to render, what a deep link parses into, and why an overlay closing on
// Back is a property of the stack rather than of the modal.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_router::{link_of, path_of, query_param, LinkError, Route, Router};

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
