// Responsibility: The desktop boot — window, backend, engine, the reload loop and the event loop.

use super::imports::*;

impl AppConfig {
    #[cfg(feature = "desktop")]
    fn logical_size(window: &winit::window::Window) -> ((u32, u32), (u32, u32), f64) {
        let physical = window.inner_size();
        let (pw, ph) = (physical.width.max(1), physical.height.max(1));
        let scale = window.scale_factor();
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        // A logical size is a physical one divided by the scale: `narrow` rounds it
        // and clamps it into a `u32`, and the floor of one logical pixel keeps a
        // window from reporting a zero-sized surface.
        let (lw, lh) = (
            narrow::counted(pw as f64 / scale, u32::MAX, Rounding::Nearest).max(1),
            narrow::counted(ph as f64 / scale, u32::MAX, Rounding::Nearest).max(1),
        );
        ((pw, ph), (lw, lh), scale)
    }

    fn create_window(
        &self,
        event_loop: &winit::event_loop::EventLoop<()>,
    ) -> Arc<winit::window::Window> {
        Arc::new(
            WindowBuilder::new()
                .with_title(&self.title)
                .with_inner_size(winit::dpi::LogicalSize::new(self.width, self.height))
                .with_fullscreen(
                    self.fullscreen
                        .then(|| winit::window::Fullscreen::Borderless(None)),
                )
                .with_resizable(self.resizable)
                .with_visible(self.visible)
                .build(event_loop)
                .unwrap(),
        )
    }

    fn create_backend(
        &mut self,
        window: &Arc<winit::window::Window>,
        size: (u32, u32),
    ) -> Box<dyn Backend> {
        let factory = self
            .backend_factory
            .expect("pass `riode_engine_wgpu::create_backend` via `AppConfig::backend_factory`");
        factory(Arc::clone(window), size.0, size.1)
            .unwrap_or_else(|e| panic!("backend init failed: {e:?}"))
    }

    /// The code-swap loop's setup: whether it runs, which builder feeds it, what it watches.
    ///
    /// Absent without the feature; the stub below answers the same tuple so the startup
    /// banner prints "not watching" instead of needing a second shape.
    #[cfg(feature = "hot-reload")]
    fn setup_hot_reload(
        &mut self,
        dev_console: DevConsole,
    ) -> (bool, Option<&'static str>, Option<std::path::PathBuf>) {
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
    ) -> (bool, Option<&'static str>, Option<std::path::PathBuf>) {
        (false, None, None)
    }

    /// Builds the root under the boot's build window and hands back the engine that owns it.
    ///
    /// The factory is the value the reload loop re-runs; without the feature it is a
    /// one-shot, because nothing else can ask for the root a second time.
    fn boot_engine<E: IntoElement, F: Fn() -> E + 'static>(
        &mut self,
        root_fn: F,
        logical: (u32, u32),
        scale: f64,
    ) -> Engine {
        let phase_started = std::time::Instant::now();
        let runtime = self
            .runtime
            .take()
            .unwrap_or_else(|| Rc::new(RefCell::new(ReactiveRuntime::new())));
        #[cfg(feature = "hot-reload")]
        let root_factory: SharedFactory = Rc::new(move || root_fn().into_element());
        #[cfg(not(feature = "hot-reload"))]
        let root_factory: Rc<dyn Fn() -> crate::dsl::Element> =
            Rc::new(move || root_fn().into_element());
        let cx = Cx::new(Rc::clone(&runtime));

        runtime.borrow_mut().begin_build_window();
        let root = cx.enter_keyed("root", || root_factory()).into_element();
        let (lw, lh) = logical;
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, lw, lh);
        engine.set_scale_factor(narrow::factor(scale));
        engine.set_background(self.background);
        #[cfg(feature = "hot-reload")]
        engine.set_root_factory(Rc::clone(&root_factory));
        runtime.borrow_mut().end_build_window(true);
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::UiBuild,
            phase_started.elapsed(),
        );
        engine
    }

    pub fn run<E: IntoElement, F: Fn() -> E + 'static>(mut self, root_fn: F) {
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
        let startup_started = std::time::Instant::now();
        let phase_started = std::time::Instant::now();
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

        let phase_started = std::time::Instant::now();
        let event_loop = EventLoopBuilder::with_user_event()
            .build()
            .unwrap_or_else(super::runner::fail_display_init);
        let proxy = event_loop.create_proxy();
        let window = self.create_window(&event_loop);
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::Window,
            phase_started.elapsed(),
        );

        let ((pw, ph), (lw, lh), scale) = Self::logical_size(&window);
        let engine = self.boot_engine(root_fn, (lw, lh), scale);
        engine.runtime().borrow_mut().set_on_dirty({
            let proxy = proxy.clone();
            move || {
                _ = proxy.send_event(());
            }
        });
        // A finished task has queued a result but written no signal, so `on_dirty` cannot fire for
        // it: applying it needs a frame the completion has to ask for from the worker thread. The
        // proxy is the ask; the mutex is only what makes it `Sync`, since `send_event` needs `&self`.
        //
        // `parking_lot`, because the only failure a `std` lock could report here is poison — and a
        // wake handle that skips its wake because an unrelated panic poisoned the guard is a frame
        // that is never drawn again (§5.2's "an `if let Ok(guard)` that silently skips work").
        engine.runtime().borrow_mut().set_wake_handle({
            let proxy = parking_lot::Mutex::new(proxy);
            move || {
                _ = proxy.lock().send_event(());
            }
        });

        let phase_started = std::time::Instant::now();
        let backend = self.create_backend(&window, (pw, ph));
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::Backend,
            phase_started.elapsed(),
        );

        let phase_started = std::time::Instant::now();
        let (hot_reload, build_engine, watch_dir) = self.setup_hot_reload(dev_console);
        report_startup_phase(
            &mut self.extensions,
            StartupPhase::HotReload,
            phase_started.elapsed(),
        );

        let backend_info = backend.startup_info();
        for extension in &mut self.extensions {
            extension.on_backend_startup(&backend_info);
        }
        for timing in backend.startup_phases() {
            for extension in &mut self.extensions {
                extension.on_backend_startup_phase(timing);
            }
        }
        console::startup(console::StartupInfo {
            mode: dev_console,
            title: &self.title,
            build_engine,
            backend: &backend_info,
            watching: watch_dir.as_deref(),
            hot_reload,
            elapsed: startup_started.elapsed(),
        });

        run_event_loop(
            event_loop,
            window,
            engine,
            backend,
            self.extensions,
            self.fps_limit,
            dev_console,
            hot_reload,
        );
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
