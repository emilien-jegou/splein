// Responsibility: Build-time vector icon assets for the Optype showcase.

use riode::prelude::*;
use riode::scene::ImageSource;

/// Every icon the Optype chrome draws, baked from SVG at its display size.
#[derive(Clone)]
pub struct AppIcons {
    pub logo: ImageSource,
    pub search: ImageSource,
    pub filter: ImageSource,
    pub folder: ImageSource,
    pub storage: ImageSource,
    pub link: ImageSource,
    pub star: ImageSource,
}

impl AppIcons {
    pub fn load() -> Self {
        Self {
            logo: include_svg!("assets/logo.svg", 24, 24),
            search: include_svg!("assets/search.svg", 16, 16),
            filter: include_svg!("assets/filter.svg", 16, 16),
            folder: include_svg!("assets/folder.svg", 18, 18),
            storage: include_svg!("assets/storage.svg", 16, 16),
            link: include_svg!("assets/link.svg", 10, 10),
            star: include_svg!("assets/star.svg", 15, 15),
        }
    }
}
