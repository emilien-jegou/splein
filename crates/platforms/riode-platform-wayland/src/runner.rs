// Responsibility: Boots the overlay — connection, layer surface, engine, backend, hot reload — and pumps its loop.
//
// The port is the surface target plus the backend; everything this file does is policy a host has
// to have anyway: which protocols to bind, when the UI image is rebuilt, and how the loop waits.
// Nothing here names a rasterizer, an SHM pool, or a per-island surface.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::{LayerShell, LayerSurface};
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, Proxy};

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
use riode_shared::backend::{Presenting, WgpuContext, WgpuRenderer};

use crate::host::{HostConfig, HostSurface, OverlayHost};
use crate::item_hints::{bind_item_manager, item_for_surface};
use crate::poll::{wait_readable, Readiness};
use crate::surface::{create_bottom_surface, create_overlay_surface};
use crate::{bind_manager, effect_for_surface, wayland_surface_target, WaylandBackend};

/// How the overlay surface covers the output.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SurfacePolicy {
    /// Fullscreen click-through layer (desktop-glass shape).
    Fullscreen,
    /// Fixed-size bottom-anchored layer (dock shape); the size comes from
    /// the hot window chrome at boot and layer-shell configure after.
    BottomFixed,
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
    /// Pointer bridge (SCTK → engine) and a surface-sized input region.
    /// Off = click-through overlay that never takes pointer.
    pub interactive: bool,
    /// Boot font, e.g. `include_bytes!(".../inter-var.ttf")`.
    pub font_bytes: &'static [u8],
    /// The backdrop treatment the compositor should draw behind this surface, as a paint the engine
    /// composes. `None` keeps the compositor's own fallback (plain blur), which is what a plain
    /// overlay wants.
    ///
    /// Only the paint's *composite* chain rides the wire: its surface phase is this surface's own
    /// content, which the compositor already has. See [`crate::stage::stages_for`].
    pub backdrop: Option<riode_shared::prelude::LayerPaint>,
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
    let (width, height) = boot_size(&runner);

    let conn = Connection::connect_to_env()?;
    let (globals, mut event_queue) = registry_queue_init(&conn)?;
    let qh = event_queue.handle();

    let compositor_state = CompositorState::bind(&globals, &qh)?;
    let layer_shell = LayerShell::bind(&globals, &qh)?;
    let seat_state = SeatState::new(&globals, &qh);
    let output_state = OutputState::new(&globals, &qh);
    let output = output_state.outputs().next();
    let layer = match cfg.surface {
        SurfacePolicy::Fullscreen => create_overlay_surface(
            &compositor_state,
            &layer_shell,
            output.as_ref(),
            &qh,
            cfg.namespace,
        ),
        SurfacePolicy::BottomFixed => create_bottom_surface(
            &compositor_state,
            &layer_shell,
            output.as_ref(),
            &qh,
            cfg.namespace,
            (width, height),
        ),
    };

    // Glass is a hint on this one surface. Both managers are optional: without the plugin the
    // overlay renders, it just has no refraction.
    let bg_manager = bind_manager(&globals, &qh)
        .map_err(|e| tracing::warn!("{}: no ext-background-effect-v1 ({e:?})", cfg.namespace))
        .ok();
    let item_manager = bind_item_manager(&globals, &qh)
        .map_err(|e| tracing::warn!("{}: no riode-item-v1 ({e:?})", cfg.namespace))
        .ok();
    let effect = bg_manager
        .as_ref()
        .map(|manager| effect_for_surface(manager, &qh, layer.wl_surface()));
    let item = item_manager
        .as_ref()
        .map(|manager| item_for_surface(manager, &qh, layer.wl_surface()));

    let dev = DevSupervisor::new(Box::new(runner));

    // The engine presents through a swapchain on this surface: physical px in, logical px laid out.
    // The environment is read here — at the host bootstrap, once, for the whole app — and the
    // engine below never reads it again: a frame's picture must not depend on when a variable was
    // consulted (`roadmap/audit.md` M7).
    let options = riode_engine_wgpu::RenderOptions::from_env();
    let gpu = pollster::block_on(WgpuContext::init_target(
        // SAFETY: `layer` and `conn` outlive the surface target (they outlive the loop).
        unsafe { surface_target(&conn, &layer) },
        riode_engine_wgpu::Extent::new(width, height),
        options,
    ))
    .map_err(|e| format!("{}: gpu init failed: {e}", cfg.namespace))?;

    let mut host = OverlayHost::new(
        qh,
        RegistryState::new(&globals),
        seat_state,
        output_state,
        compositor_state,
        HostSurface {
            layer,
            width,
            height,
            configured: false,
            waiting_for_frame: false,
        },
        build_engine(cfg, width, height),
        WaylandBackend::new(
            Presenting::new(WgpuRenderer::new(gpu)).map_err(|e| format!("presenting: {e}"))?,
            1.0,
        ),
        HostConfig {
            namespace: cfg.namespace.to_string(),
            interactive: cfg.interactive,
            backdrop: cfg.backdrop.clone(),
        },
        effect,
        item,
        dev,
    );

    // Frame callbacks, configure, and pointer events all arrive here; between them the loop laps
    // hot reload. A timed wait, not a blocking dispatch: a rebuild must not wait for the mouse.
    loop {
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
                ));
            }
        }
    }
}

/// Builds the engine over the placeholder root; the first hot lap swaps in the real UI.
fn build_engine(cfg: &OverlayConfig, width: u32, height: u32) -> Engine {
    text::load_font(cfg.font_bytes);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let cx = Cx::new(Rc::clone(&runtime));
    let factory = OverlayHost::boot_factory();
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

/// The `wgpu::SurfaceTarget` for a layer surface, as the raw handle pair wgpu takes.
///
/// # Safety
///
/// The caller keeps both proxies alive for as long as the target's surface: the pointers are
/// handed to the graphics backend as-is.
unsafe fn surface_target(
    conn: &Connection,
    layer: &LayerSurface,
) -> wgpu::SurfaceTarget<'static> {
    let surface = NonNull::new(layer.wl_surface().id().as_ptr().cast()).expect("live wl_surface");
    let display = NonNull::new(conn.display().id().as_ptr().cast()).expect("live wl_display");
    wayland_surface_target(surface, display)
}

