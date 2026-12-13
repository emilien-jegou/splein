// Responsibility: The desktop boot — declaring the windows, then handing the event loop what it drives.

use super::imports::*;
use super::runner::{boot::WindowBoot, Runner, StartupReport};
use super::window::{RootFactory, WindowDecl, WindowOptions, Windows};

impl AppConfig {
    /// The main window's options, from the builder calls that used to describe the only window.
    pub(crate) fn main_options(&self) -> WindowOptions {
        WindowOptions {
            title: self.title.clone(),
            width: self.width.max(1),
            height: self.height.max(1),
            resizable: self.resizable,
            visible: self.visible,
            fullscreen: self.fullscreen,
            min_width: self.min_width,
            min_height: self.min_height,
            decorated: self.decorated,
            icon: self.icon.clone(),
        }
    }

    /// The app's declaration list, main window first.
    ///
    /// Main is index 0 because every other identity follows from it: `use_window().show("settings")`
    /// resolves through the same table, and a log line or an a11y tree can name the window a process
    /// was started to show without a special case.
    fn declarations(&mut self, root_fn: RootFactory) -> Windows {
        let mut windows = Windows::new();
        windows.declare("main", self.main_options(), root_fn);
        for decl in std::mem::take(&mut self.windows) {
            let WindowDecl { key, options, root } = decl;
            windows.declare(key, options, root);
        }
        windows
    }

    /// The code-swap loop's setup: whether it runs, which builder feeds it, what it watches.
    ///
    /// Absent without the feature; the stub below answers the same tuple so the startup
    /// banner prints "not watching" instead of needing a second shape.
    #[cfg(feature = "hot-reload")]
    fn setup_hot_reload(
        &mut self,
        dev_console: DevConsole,
    ) -> (bool, Option<&'static str>, Option<PathBuf>) {
        let hot_reload = self.hot_reload_override.unwrap_or_else(|| {
            cfg!(debug_assertions) && !std::env::args().any(|arg| arg == "--no-hot")
        });
        if !hot_reload {
            return (false, None, None);
        }
        let build_engine;
        let runner: Box<dyn BuildRunner> = if let Some(runner) = self.hot_reload_runner.take() {
            build_engine = Some("Custom");
            runner
        } else {
            let use_blaze = std::process::Command::new("blaze")
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success());
            if use_blaze {
                build_engine = Some("Blaze");
                Box::new(crate::hot_reload::BlazeRunner::auto_detect())
            } else {
                build_engine = Some("Cargo");
                Box::new(CargoRunner::auto_detect())
            }
        };
        let watch_dir = Some(runner.watch_dir());
        self.extensions
            .push(Box::new(ComponentReloadExtension::with_console(
                runner,
                dev_console,
            )));
        (true, build_engine, watch_dir)
    }

    /// No feature, no loop: nothing to build and nothing to watch.
    #[cfg(not(feature = "hot-reload"))]
    fn setup_hot_reload(
        &mut self,
        _dev_console: DevConsole,
    ) -> (bool, Option<&'static str>, Option<PathBuf>) {
        (false, None, None)
    }

    /// Runs the app on winit's event loop, the desktop door.
    ///
    /// A platform that has a loop winit cannot express (a layer shell, an activity the OS pauses)
    /// calls [`run_on`](Self::run_on) with its own host instead; everything below this line is the
    /// same in both cases.
    pub fn run<E: IntoElement, F: Fn() -> E + 'static>(self, root_fn: F) {
        let host: Box<dyn HostLoop> = match WinitHost::build() {
            Ok(host) => Box::new(host),
            Err(error) => super::runner::fail_display_init(error),
        };
        self.run_on(root_fn, host);
    }

    /// Runs the app on the host the caller supplies.
    ///
    /// This stays the composition root: a host brings its loop and answers four questions, and
    /// every decision about a window — when to open one, what a close means, when to sleep — remains
    /// riode's. A platform crate is therefore a dependency of the app, never the other way around.
    pub fn run_on<E: IntoElement, F: Fn() -> E + 'static>(
        mut self,
        root_fn: F,
        host: Box<dyn HostLoop>,
    ) {
        // The desktop's motion preference is asked once, here, and before the host's own hooks: a
        // host that sets the preference itself has the last word, and the platform's answer is the
        // default rather than an override. Read before the window exists so no builder can glide
        // ahead of the answer, and pulled rather than watched — winit exposes no portable signal for
        // it, and a subscription to a file nobody is required to write would be a bigger promise
        // than this makes.
        if let Some(reduced) = super::motion::platform_reduced_motion() {
            crate::foundation::set_reduced_motion(reduced);
        }
        for before_run in std::mem::take(&mut self.before_run) {
            before_run(&self);
        }
        let startup_started = Instant::now();
        let phase_started = Instant::now();
        let dev_console = self.dev_console.unwrap_or({
            if cfg!(debug_assertions) {
                DevConsole::Normal
            } else {
                DevConsole::Off
            }
        });
        let tracing_mode = if cfg!(debug_assertions) {
            dev_console
        } else {
            DevConsole::Verbose
        };
        crate::dev::init_dev_logging(tracing_mode);
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::Logging,
            phase_started.elapsed(),
        );

        let phase_started = Instant::now();
        let root_factory: RootFactory = Rc::new(move || root_fn().into_element());
        let windows = Rc::new(self.declarations(root_factory));
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::Window,
            phase_started.elapsed(),
        );

        let phase_started = Instant::now();
        let (hot_reload, build_engine, watch_dir) = self.setup_hot_reload(dev_console);
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::HotReload,
            phase_started.elapsed(),
        );

        let backend_factory = self
            .backend_factory
            .expect("pass `riode_engine_wgpu::create_backend` via `AppConfig::backend_factory`");
        let boot = WindowBoot::new(
            windows,
            backend_factory,
            self.background,
            self.runtime.take(),
        );
        let waker = host.waker();
        let mut session = Session::new(
            Runner {
                boot,
                extensions: std::mem::take(&mut self.extensions),
                fps_limit: self.fps_limit,
                dev_console,
                hot_reload,
                startup: StartupReport {
                    title: self.title.clone(),
                    build_engine,
                    watch_dir,
                    started: startup_started,
                },
            },
            waker,
        );
        host.run(Box::new(move |host, event| session.event(host, event)));
    }
}

#[cfg(feature = "desktop")]
fn report_startup_phase(
    extensions: &mut [Box<dyn AppExtension>],
    phase: StartupPhase,
    elapsed: std::time::Duration,
) {
    for extension in extensions {
        extension.on_startup_phase(phase, elapsed);
    }
}
