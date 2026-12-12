// Responsibility: Boots the overlay — connection, protocol states, engine factory, hot reload — and pumps its loop.
//
// The port is the surface target plus the backend; everything this file does is policy a host has
// to have anyway: which protocols to bind, when the UI image is rebuilt, and how the loop waits.
// Nothing here names a rasterizer, an SHM pool, or a per-island surface.
//
// What it no longer does is bind *a* surface. How many screens the app covers is a policy
// ([`OutputPolicy`]), and the surfaces themselves belong to [`crate::host::OverlayHost`], which opens
// one per output and routes every event by the surface the protocol named.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use wayland_client::globals::registry_queue_init;
use wayland_client::Connection;

use riode_shared::foundation::Color;
use riode_shared::hot_reload::builder::cargo::CargoRunner;
use riode_shared::hot_reload::builder::BuildRunner;
use riode_shared::dev::DevConsole;
use riode_shared::hot_reload::{DevSupervisor, DylibReloader, HotWindowInfo};
use riode_shared::hot_reload::contract::LoadedUiContract;
use riode_shared::prelude::*;
use riode_shared::reactive::{Cx, ReactiveRuntime};
use riode_shared::runtime::Engine;
use riode_shared::text;
use riode_shared::backend::RenderOptions;

use crate::host::{EngineFactory, HostBoot, HostConfig, OverlayHost};
use crate::item_hints::bind_item_manager;
use crate::poll::{wait_readable, Readiness};
use crate::bind_manager;

/// How the overlay surface covers its output.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SurfacePolicy {
    /// Fullscreen click-through layer (desktop-glass shape).
    Fullscreen,
    /// Fixed-size bottom-anchored layer (dock shape); the size comes from
    /// the hot window chrome at boot and layer-shell configure after.
    BottomFixed,
}

/// Which outputs this app covers.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OutputPolicy {
    /// One surface per monitor, including monitors connected while it runs. What a bar, a dock or a
    /// desktop overlay wants: a shell that covers one screen is not a shell.
    EveryOutput,
    /// A single surface, on the first output the compositor advertises.
    FirstOutput,
}

/// Where the hot UI comes from: the generative example crate, or the
/// app's own cdylib target (standalone — sources live next to the app,
/// no `examples/` dir needed).
pub struct HotConfig {
    /// Cargo package whose cdylib holds the UI (rebuilt by the loop).
    pub package: &'static str,
    /// Example name inside the generative crate (`None` builds the package itself).
    pub example: Option<&'static str>,
    /// Watch dir, workspace-root-relative (`None` = the package's own sources).
    pub watch_dir: Option<&'static str>,
}

/// Everything an overlay app configures. Connection, presentation, the
/// pointer bridge and hot reload are the runner's job.
pub struct OverlayConfig {
    /// Layer namespace + log prefix (e.g. `"dock"`, `"desktop-glass"`).
    pub namespace: &'static str,
    pub hot: HotConfig,
    pub surface: SurfacePolicy,
    /// Which monitors get a surface. Wants [`OutputPolicy::EveryOutput`] for a bar or a dock, and
    /// [`OutputPolicy::FirstOutput`] when there should be exactly one.
    pub outputs: OutputPolicy,
    /// Pointer bridge (SCTK → engine) and a surface-sized input region.
    /// Off = click-through overlay that never takes pointer.
    pub interactive: bool,
    /// Boot font, e.g. `include_bytes!(".../inter-var.ttf")`.
    pub font_bytes: &'static [u8],
    /// The backdrop treatment the compositor should draw behind each surface, as a paint the engine
    /// composes. `None` keeps the compositor's own fallback (plain blur), which is what a plain
    /// overlay wants.
    ///
    /// Only the paint's *composite* chain rides the wire: its surface phase is the surface's own
    /// content, which the compositor already has. See [`crate::stage::stages_for`].
    pub backdrop: Option<riode_shared::foundation::LayerPaint>,
}

/// How long the loop waits for wayland traffic before it laps hot reload again.
const IDLE_WAIT: Duration = Duration::from_millis(100);

/// Fallback size when the UI image has no chrome to read.
const FALLBACK_SIZE: (u32, u32) = (900, 220);

/// Boots an overlay and runs its loop until the connection drops.
pub fn overlay_run(cfg: &OverlayConfig) -> Result<(), Box<dyn std::error::Error>> {
    // The overlay's glass is the compositor plugin's job, so a demo view must drop
    // its own fake window background or the two double-draw. The readers are the
    // overlay demo views (`prism_only`, `dock`), which is why this is a process
    // variable and not a config field: the value has to be visible to code that
    // runs before this runner returns. Set before any thread starts, so the
    // `set_var` stays on the single-threaded side of the boot.
    std::env::set_var("RIODE_COMPOSITOR_GLASS", "1");
    riode_shared::dev::init_dev_logging(DevConsole::Normal);

    // The workspace is a build input, not a guess: an overlay launched from a
    // desktop entry or a systemd unit has `/` as its working directory, and
    // `cargo build` there fails before a pixel is drawn. Ask, and say what to set.
    let workspace = match std::env::var_os("RIODE_WORKSPACE_ROOT") {
        Some(root) => std::path::PathBuf::from(root),
        None => std::env::current_dir().map_err(|error| {
            std::io::Error::other(format!(
                "{}: cannot determine the working directory ({error}); \
                 set RIODE_WORKSPACE_ROOT to the cargo workspace",
                cfg.namespace
            ))
        })?,
    };

    let runner = CargoRunner::builder()
        .package(cfg.hot.package.to_string())
        .maybe_example(cfg.hot.example.map(str::to_string))
        .workspace_root(workspace.clone())
        .maybe_watch_dir(cfg.hot.watch_dir.map(|dir| workspace.join(dir)))
        .build();
    // Boot build is blocking: the first frame already shows the real UI, not the placeholder.
    let build_log = std::env::temp_dir().join(format!(
        "{}-hot-boot-{}.log",
        cfg.namespace,
        std::process::id()
    ));
    if let Err(tail) = runner.blocking_build(&build_log) {
        eprintln!(
            "{}: hot-reload boot build failed; log: {}",
            cfg.namespace,
            build_log.display()
        );
        for line in &tail {
            eprintln!("{}: hot build | {line}", cfg.namespace);
        }
        // The log is kept: the error below names it, and a caller that reports the
        // failure must not point at a file this function already deleted.
        // A library does not end the process: the caller decides what a failed dev
        // build means (a hot-reload-enabled binary may fall back to its own frame).
        return Err(Box::new(std::io::Error::other(format!(
            "{}: hot-reload boot build failed; log: {}",
            cfg.namespace,
            build_log.display()
        ))));
    }
    let boot_size = boot_size(&runner);

    // Loaded once for the whole process: the text context is shared, so a second surface must not
    // register the same face again.
    text::load_font(cfg.font_bytes);

    let conn = Connection::connect_to_env()?;
    let (globals, mut event_queue) = registry_queue_init(&conn)?;
    let qh = event_queue.handle();

    let compositor_state = CompositorState::bind(&globals, &qh)?;
    let layer_shell = LayerShell::bind(&globals, &qh)?;
    let seat_state = SeatState::new(&globals, &qh);
    let output_state = OutputState::new(&globals, &qh);

    // Glass is a hint on each surface. Both managers are optional: without the plugin the overlay
    // renders, it just has no refraction.
    let effect_manager = bind_manager(&globals, &qh)
        .map_err(|e| tracing::warn!("{}: no ext-background-effect-v1 ({e:?})", cfg.namespace))
        .ok();
    let item_manager = bind_item_manager(&globals, &qh)
        .map_err(|e| tracing::warn!("{}: no riode-item-v1 ({e:?})", cfg.namespace))
        .ok();

    let dev = DevSupervisor::new(Box::new(runner));
    let build_engine: EngineFactory = Rc::new(engine_for_surface);

    let mut host = OverlayHost::new(HostBoot {
        conn,
        qh,
        registry_state: RegistryState::new(&globals),
        seat_state,
        output_state,
        compositor_state,
        layer_shell,
        effect_manager,
        item_manager,
        cfg: HostConfig {
            namespace: cfg.namespace.to_string(),
            interactive: cfg.interactive,
            backdrop: cfg.backdrop.clone(),
            surface: cfg.surface,
            outputs: cfg.outputs,
            boot_size,
            // Read once, here, for every surface this app will ever open: a frame's picture must not
            // depend on when a variable was consulted (`roadmap/audit.md` M7).
            options: RenderOptions::from_env(),
        },
        build_engine,
        dev,
    });

    // Frame callbacks, configure, hotplug and pointer events all arrive here; between them the loop
    // laps hot reload and opens any surface a newly announced output is owed. A timed wait, not a
    // blocking dispatch: a rebuild or a monitor must not wait for the mouse.
    loop {
        host.open_pending();
        if host.hot_poll() {
            host.boot_present();
        }
        let Some(guard) = event_queue.prepare_read() else {
            event_queue.dispatch_pending(&mut host)?;
            continue;
        };
        match wait_readable(guard.connection_fd(), IDLE_WAIT) {
            Readiness::Readable => {
                guard.read()?;
                event_queue.dispatch_pending(&mut host)?;
            }
            // A quiet desktop and an interrupted wait are the same instruction:
            // lap again. A closed connection is not.
            Readiness::Idle | Readiness::Interrupted => {}
            Readiness::Failed(error) => {
                return Err(format!(
                    "{}: the wayland connection is gone: {error}",
                    cfg.namespace
                )
                .into());
            }
        }
    }
}

/// Builds one surface's engine over the placeholder root; the first hot lap swaps in the real UI.
///
/// The font is already loaded — it is shared, and registering it once per surface would be wrong —
/// so what is per surface here is the runtime and the tree.
fn engine_for_surface(width: u32, height: u32) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let cx = Cx::new(Rc::clone(&runtime));
    let factory = crate::reload::placeholder_factory();
    runtime.borrow_mut().begin_build_window();
    let root = cx.enter_keyed("root", || factory()).into_element();
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, width, height);
    runtime.borrow_mut().end_build_window(true);
    engine.set_background(Color::TRANSPARENT);
    engine
}

/// Boot size from the UI image's chrome, so the first frame is already the right size.
fn boot_size(runner: &dyn BuildRunner) -> (u32, u32) {
    let mut loader = DylibReloader::new(runner.lib_path());
    if !loader.refresh() {
        return FALLBACK_SIZE;
    }
    let info: HotWindowInfo = LoadedUiContract::resolve(&loader)
        .map(|contract| contract.window_info)
        .unwrap_or_else(|err| {
            eprintln!("riode: boot image contract invalid ({err}); using fallback size");
            HotWindowInfo::fallback()
        });
    (info.width.max(1), info.height.max(1))
}
