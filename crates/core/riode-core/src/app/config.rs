// Responsibility: Declarative configuration builder for application windowing, backends, and live hot-reloading.

use super::extension::AppExtension;
use super::window::{RootFactory, WindowDecl, WindowIcon, WindowOptions};
use crate::dsl::element::IntoElement;
#[cfg(feature = "desktop")]
use super::runner::BackendFactory;
use super::runner::FpsLimit;
use crate::foundation::Color;
#[cfg(feature = "hot-reload")]
use crate::hot_reload::builder::BuildRunner;
use crate::reactive::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

/// Declarative builder for application window initialization and execution.
pub struct AppConfig {
    pub(crate) title: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fullscreen: bool,
    pub(crate) resizable: bool,
    pub(crate) visible: bool,
    /// Smallest logical size the window manager may shrink the main window to.
    pub(crate) min_width: Option<u32>,
    pub(crate) min_height: Option<u32>,
    /// Whether the window manager draws the main window's chrome.
    pub(crate) decorated: bool,
    /// The main window's icon, when it has one.
    pub(crate) icon: Option<WindowIcon>,
    pub(crate) fonts: Vec<(String, Vec<u8>)>,
    /// Whether the host's own font families are loaded alongside the declared ones.
    pub(crate) system_fonts: bool,
    pub(crate) background: Color,
    #[cfg(feature = "desktop")]
    pub(crate) backend_factory: Option<BackendFactory>,
    pub(crate) extensions: Vec<Box<dyn AppExtension>>,
    pub(crate) runtime: Option<Rc<RefCell<ReactiveRuntime>>>,
    pub(crate) fps_limit: FpsLimit,
    /// Whether to run the code-swap loop; absent when the feature is, because then there
    /// is no loop to override.
    #[cfg(feature = "hot-reload")]
    pub(crate) hot_reload_override: Option<bool>,
    #[cfg(feature = "hot-reload")]
    pub(crate) hot_reload_runner: Option<Box<dyn BuildRunner>>,
    pub(crate) dev_console: Option<crate::dev::DevConsole>,
    pub(crate) before_run: Vec<BeforeRunHook>,
    /// The windows declared beside the main one, in declaration order.
    ///
    /// Filled by [`AppConfig::window`] and turned into the app's [`Windows`](super::window::Windows)
    /// at boot, with the main window — the one `run(|| …)` declares — placed first.
    pub(crate) windows: Vec<WindowDecl>,
}

/// A hook the runtime invokes once before the first root build.
pub(crate) type BeforeRunHook = Box<dyn FnOnce(&AppConfig)>;

impl AppConfig {
    pub fn new() -> Self {
        Self {
            title: "Aurora Application".into(),
            width: 800,
            height: 600,
            fullscreen: false,
            resizable: true,
            visible: true,
            min_width: None,
            min_height: None,
            decorated: true,
            icon: None,
            fonts: Vec::new(),
            system_fonts: true,
            background: Color::WHITE,
            #[cfg(feature = "desktop")]
            backend_factory: None,
            extensions: Vec::new(),
            runtime: None,
            fps_limit: FpsLimit::Auto,
            #[cfg(feature = "hot-reload")]
            hot_reload_override: None,
            #[cfg(feature = "hot-reload")]
            hot_reload_runner: None,
            dev_console: None,
            before_run: Vec::new(),
            windows: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Registers a font face under `name`: the family name `font-family` will
    /// select it by.
    ///
    /// `name` is the caller's word for the face, like CSS
    /// `@font-face { font-family: … }`, and it wins where the face's own `name`
    /// table spells the same name; both spellings resolve otherwise. When no face
    /// is registered, the embedded Inter is loaded instead — declaring one
    /// replaces that default rather than adding to it.
    pub fn font(mut self, name: &str, bytes: &[u8]) -> Self {
        self.fonts.push((name.to_string(), bytes.to_vec()));
        self
    }

    /// The collected faces and the family names they answer to, for hosts that
    /// must hand them to the shaping stack themselves (the engine core is
    /// font-agnostic).
    pub fn fonts(&self) -> &[(String, Vec<u8>)] {
        &self.fonts
    }

    /// Whether to load the host's font families. On by default.
    ///
    /// A machine's fonts are part of the machine, not of the app: a text run
    /// shaped against whatever this host happens to have installed has a
    /// different advance, a different fallback and a different rasterization
    /// cost on the next host. An app that wants its own text to look native
    /// keeps this on; a measurement that must reproduce — a benchmark — turns it
    /// off and declares the face it means with [`font`](Self::font), or accepts
    /// the embedded default when it declares none.
    pub fn system_fonts(mut self, enabled: bool) -> Self {
        self.system_fonts = enabled;
        self
    }

    /// Whether the host's families are part of this app's font stack.
    pub fn uses_system_fonts(&self) -> bool {
        self.system_fonts
    }

    /// Declares a second window: what `use_window().show(key)` opens.
    ///
    /// The window is a *declaration*, not an object: nothing is built until a view asks for it
    /// (`windows.md`), and its root function is the code that builds it, so every pane is a
    /// `Fn() -> impl IntoElement` the compiler checked, exactly like the main one.
    ///
    /// The root runs in the new window's own reactive runtime. State that has to cross a window
    /// boundary is therefore the app's own `Rc` captured by both closures — a framework-blessed
    /// shared scope would be a channel later, not an ambient today.
    ///
    /// ```ignore
    /// App::config()
    ///     .window("settings", WindowOptions::new("Settings", 480, 360), || Settings())
    ///     .run(|| Page());
    /// ```
    ///
    /// Declaring the same key twice keeps the first: a key that resolved to two windows would make
    /// `show(key)` a coin toss.
    pub fn window<E, F>(mut self, key: &'static str, options: WindowOptions, root: F) -> Self
    where
        E: IntoElement,
        F: Fn() -> E + 'static,
    {
        if self.windows.iter().any(|decl| decl.key == key) {
            tracing::warn!("riode: window key {key:?} declared twice; the first declaration wins");
            return self;
        }
        let root: RootFactory = Rc::new(move || root().into_element());
        self.windows.push(WindowDecl { key, options, root });
        self
    }

    /// Registers an integration hook to run before application startup begins.
    ///
    /// The hook can inspect the complete configuration while keeping domain-specific setup out of
    /// the core runtime. Hooks append and all are run in registration order.
    pub fn before_run(mut self, hook: impl FnOnce(&AppConfig) + 'static) -> Self {
        self.before_run.push(Box::new(hook));
        self
    }

    pub fn size(mut self, w: u32, h: u32) -> Self {
        self.width = w.max(1);
        self.height = h.max(1);
        self
    }

    /// Whether the window manager may resize the application window.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Opens the window fullscreen. A kiosk build reads better as a builder call than as a fork.
    pub fn fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    /// Creates the window hidden, for an app that shows it when its first frame is ready.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets the smallest size the window manager may shrink the window to, in logical px.
    ///
    /// A minimum is for content that cannot reflow below a size: without one, dragging the edge
    /// simply keeps going and the app draws into a window with nothing in it.
    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.min_width = Some(width.max(1));
        self.min_height = Some(height.max(1));
        self
    }

    /// Whether the window manager draws the title bar and frame.
    ///
    /// `false` is the first half of drawing your own chrome: the app paints the bar and drags the
    /// window, and the platform stops drawing a second one above it.
    pub fn decorations(mut self, decorated: bool) -> Self {
        self.decorated = decorated;
        self
    }

    /// The icon a task switcher shows for the window.
    ///
    /// Pixels, not a file: riode has no decoder on this path, and an app that ships a PNG decodes it
    /// where it already depends on one. See [`WindowIcon`](crate::app::window::WindowIcon).
    pub fn window_icon(mut self, icon: WindowIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn background(mut self, color: impl Into<Color>) -> Self {
        self.background = color.into();
        self
    }

    pub fn fps_limit(mut self, limit: impl Into<FpsLimit>) -> Self {
        self.fps_limit = limit.into();
        self
    }

    #[cfg(feature = "desktop")]
    pub fn backend_factory(mut self, factory: BackendFactory) -> Self {
        self.backend_factory = Some(factory);
        self
    }

    pub fn extension(mut self, ext: impl AppExtension + 'static) -> Self {
        self.extensions.push(Box::new(ext));
        self
    }

    /// Automatically parses CLI parameters (`--width`, `--height`, `--fps`, `--uncapped`).
    pub fn parse_cli(mut self) -> Self {
        let args: Vec<String> = std::env::args().collect();
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--width" if i + 1 < args.len() => {
                    if let Ok(w) = args[i + 1].parse::<u32>() {
                        self.width = w.max(1);
                    }
                    i += 1;
                }
                "--height" if i + 1 < args.len() => {
                    if let Ok(h) = args[i + 1].parse::<u32>() {
                        self.height = h.max(1);
                    }
                    i += 1;
                }
                "--fps" if i + 1 < args.len() => {
                    if let Ok(f) = args[i + 1].parse::<u32>() {
                        self.fps_limit = FpsLimit::Custom(f);
                    }
                    i += 1;
                }
                "--uncapped" => self.fps_limit = FpsLimit::Uncapped,
                _ => {}
            }
            i += 1;
        }
        self
    }

    /// Overrides the development default for automatic hot reload.
    ///
    /// Hot reload is enabled automatically in development builds and disabled
    /// in production builds. Use `.hot_reload(false)` to opt out. Absent without the
    /// `hot-reload` feature: a build that cannot swap code has nothing to toggle.
    #[cfg(feature = "hot-reload")]
    pub fn hot_reload(mut self, enabled: bool) -> Self {
        self.hot_reload_override = Some(enabled);
        self
    }

    /// Mounts hot-reload with a custom BuildRunner (e.g. BlazeRunner for Blaze/Bazel builds).
    #[cfg(feature = "hot-reload")]
    pub fn hot_reload_with(mut self, runner: impl BuildRunner + 'static) -> Self {
        self.hot_reload_override = Some(true);
        self.hot_reload_runner = Some(Box::new(runner));
        self
    }

    /// Configures the human-readable development console.
    ///
    /// Defaults to [`DevConsole::Normal`] in development builds and
    /// [`DevConsole::Off`] in production builds. Not gated with `hot-reload`: the console
    /// sets the tracing filter and prints the frame's failures, which a shipped app keeps.
    pub fn dev_console(mut self, mode: crate::dev::DevConsole) -> Self {
        self.dev_console = Some(mode);
        self
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::new()
    }
}
