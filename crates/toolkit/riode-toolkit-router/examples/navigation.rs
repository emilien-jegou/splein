// Responsibility: Navigates a typed route stack headlessly — history, guards, layouts, links.

// `cargo run -p riode-toolkit-router --example navigation`. Routes are data: a
// link is a `to_uri` render, a deep link is a `from_uri` parse, and a guard
// decides *before* the stack moves, which is why a denial changes nothing.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_router::{
    link_of, path_of, query_param, use_router, Confirm, Guard, LinkError, Route,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    Bar,
    Launcher { query: String },
    Settings { page: &'static str },
    Palette,
}

impl Route for Screen {
    fn to_uri(&self) -> String {
        match self {
            Self::Bar => link_of(&["bar"]),
            Self::Palette => link_of(&["palette"]),
            Self::Launcher { query } if query.is_empty() => link_of(&["launcher"]),
            Self::Launcher { query } => format!("{}?query={query}", link_of(&["launcher"])),
            Self::Settings { page } => link_of(&["settings", page]),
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
                Some("network") => Ok(Self::Settings { page: "network" }),
                Some("display") => Ok(Self::Settings { page: "display" }),
                Some(bogus) => Err(LinkError::BadParameter {
                    name: "page",
                    value: bogus.to_string(),
                }),
                None => Err(LinkError::UnknownRoute(other.to_string())),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shell {
    Bar,
    Fullscreen,
}

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let shell = cx.enter_keyed("shell", || {
        use_router(Screen::Bar)
            .capacity(16)
            // Fullscreen screens get no bar, so the layout is a projection of the
            // location rather than a flag a view sets.
            .layout(|route| match route {
                Screen::Settings { .. } | Screen::Palette => Shell::Fullscreen,
                Screen::Bar | Screen::Launcher { .. } => Shell::Bar,
            })
            // A guard runs before the stack moves: a denial must leave it alone.
            .guard(|_from, to| match to {
                Screen::Settings { .. } => Guard::Deny,
                Screen::Bar | Screen::Palette => Guard::Allow,
                Screen::Launcher { .. } => Guard::Confirm(Confirm::new("leave the bar?")),
            })
            .call()
    });
    let nav = shell.router();

    println!("start: {:?} layout={:?} depth={}", nav.location_value(), shell.layout().get(), nav.depth().get());

    // A denied navigation changes nothing at all — no entry, no depth.
    nav.push(Screen::Settings { page: "network" });
    println!("denied: {:?} depth={}", nav.location_value(), nav.depth().get());
    assert_eq!(nav.location_value(), Screen::Bar);

    // A confirm parks the destination instead of applying it.
    nav.push(Screen::Launcher { query: "firefox".to_string() });
    println!("pending: {:?}", nav.pending().get());
    assert!(nav.pending().get().is_some(), "the navigation is waiting on the user");
    nav.resolve(true);
    println!("accepted: {:?} depth={}", nav.location_value(), nav.depth().get());
    assert_eq!(nav.location_value(), Screen::Launcher { query: "firefox".to_string() });

    // An overlay is a stack entry, so Back closes it without the modal knowing.
    nav.push(Screen::Palette);
    println!("overlay: {:?} layout={:?}", nav.location_value(), shell.layout().get());
    assert_eq!(shell.layout().get(), Shell::Fullscreen);
    nav.back();
    println!("after back: {:?} layout={:?}", nav.location_value(), shell.layout().get());
    assert_eq!(nav.location_value(), Screen::Launcher { query: "firefox".to_string() });

    nav.forward();
    assert!(nav.can_go_back().get());
    nav.back();

    // Deep links: a well-formed one navigates, a bad one is an error and leaves
    // the location where it was.
    nav.push_uri("riode://palette").expect("a well-formed link");
    let refused = nav.push_uri("riode://settings/bogus");
    println!("bad link: {refused:?}");
    assert!(matches!(refused, Err(LinkError::BadParameter { name: "page", .. })));
    assert_eq!(nav.location_value(), Screen::Palette);

    println!("links: {:?}", Screen::Settings { page: "display" }.to_uri());
    println!("ok");
}
