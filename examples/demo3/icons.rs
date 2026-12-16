// Responsibility: The vector icon assets the Optype showcase draws.

use riode::prelude::*;

/// Every icon the Optype chrome draws, as the markup the engine parses.
///
/// A document has no baked size, so nothing here states one: each `<svg>` sets the box it draws in
/// (`w=`/`h=`), and the same icon serves a 10-pt row and a 24-pt header at its own resolution.
#[derive(Clone)]
pub struct AppIcons {
    pub logo: &'static str,
    pub search: &'static str,
    pub filter: &'static str,
    pub folder: &'static str,
    pub storage: &'static str,
    pub link: &'static str,
    pub star: &'static str,
}

impl AppIcons {
    pub fn load() -> Self {
        Self {
            logo: include_svg!("assets/logo.svg"),
            search: include_svg!("assets/search.svg"),
            filter: include_svg!("assets/filter.svg"),
            folder: include_svg!("assets/folder.svg"),
            storage: include_svg!("assets/storage.svg"),
            link: include_svg!("assets/link.svg"),
            star: include_svg!("assets/star.svg"),
        }
    }
}
