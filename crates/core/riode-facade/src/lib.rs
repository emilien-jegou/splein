use riode_core::app::runner::BackendFactory;
use riode_core::app::{AppConfig, AppExtension, FpsLimit};
use riode_core::dsl::IntoElement;
use riode_core::foundation::Color;
use riode_core::hot_reload::{BuildRunner, DevConsole};
pub use riode_core::*;
// The one text module at last: `riode::text` IS the elements module (builder
// + shaping stack + selection math). The engine core holds no text at all.
pub use riode_elements::text;
pub use riode_elements::{g, group, image, img, svg};
// The client-side input layer: focus, tab order, key routing. A plugin over the engine, not
// part of it — re-exported here so a demo reaches it through the one name it already uses.
pub use riode_input;
pub use riode_elements_macros::bake_src;

/// The facade's `App`: the engine's [`AppConfig`] plus the text bootstrap.
///
/// The engine core is font-agnostic by design; fonts must reach the shaping
/// stack (in `riode-elements`) before the engine starts. Same policy as the
/// old core bootstrap: the configured fonts, or the embedded default when
/// none were configured.
pub struct App(AppConfig);

impl App {
    pub fn config() -> Self {
        Self(AppConfig::new())
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.0 = self.0.title(title);
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.0 = self.0.size(width, height);
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.0 = self.0.resizable(resizable);
        self
    }

    pub fn font(mut self, name: &str, bytes: &[u8]) -> Self {
        self.0 = self.0.font(name, bytes);
        self
    }

    pub fn background(mut self, color: impl Into<Color>) -> Self {
        self.0 = self.0.background(color);
        self
    }

    pub fn backend_factory(mut self, factory: BackendFactory) -> Self {
        self.0 = self.0.backend_factory(factory);
        self
    }

    pub fn fps_limit(mut self, limit: impl Into<FpsLimit>) -> Self {
        self.0 = self.0.fps_limit(limit);
        self
    }

    pub fn extension(mut self, ext: impl AppExtension + 'static) -> Self {
        self.0 = self.0.extension(ext);
        self
    }

    pub fn hot_reload(mut self, enabled: bool) -> Self {
        self.0 = self.0.hot_reload(enabled);
        self
    }

    pub fn hot_reload_with(mut self, runner: impl BuildRunner + 'static) -> Self {
        self.0 = self.0.hot_reload_with(runner);
        self
    }

    pub fn dev_console(mut self, mode: DevConsole) -> Self {
        self.0 = self.0.dev_console(mode);
        self
    }

    pub fn parse_cli(mut self) -> Self {
        self.0 = self.0.parse_cli();
        self
    }

    pub fn run<E: IntoElement, F: Fn() -> E + 'static>(self, root_fn: F) {
        let fonts = self.0.fonts();
        if fonts.is_empty() {
            text::load_font(text::DEFAULT_FONT);
        } else {
            for f in fonts {
                text::load_font(f);
            }
        }
        self.0.run(root_fn)
    }
}

pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_elements::group::GroupElement;
}

pub mod prelude;
