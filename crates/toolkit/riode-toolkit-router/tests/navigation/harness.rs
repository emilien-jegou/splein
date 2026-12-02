// Responsibility: The test fixtures — the route enum, the runtime harness, the router ctor.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime};
use riode_toolkit_router::{link_of, path_of, query_param, LinkError, Route, Router};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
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

pub fn format_query(query: &str) -> String {
    if query.is_empty() {
        String::new()
    } else {
        format!("?query={query}")
    }
}

pub fn known_page(page: &str) -> Result<&'static str, LinkError> {
    match page {
        "network" => Ok("network"),
        "display" => Ok("display"),
        other => Err(LinkError::BadParameter {
            name: "page",
            value: other.to_string(),
        }),
    }
}

pub fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

pub fn router(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Router<Test> {
    let cx = Cx::new(Rc::clone(runtime));
    cx.enter_keyed("shell", || riode_toolkit_router::use_router(Test::Bar).call())
}