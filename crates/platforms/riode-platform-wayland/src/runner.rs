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
use smithay_client_toolkit::data_device_manager::DataDeviceManagerState;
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

use crate::host::{HostBoot, HostConfig, OverlayHost};
use crate::item_hints::{bind_item_manager, RiodeItemManagerV1};
use crate::poll::{wait_readable, Readiness};
use crate::bind_manager;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

/// How the overlay surface covers its output.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SurfacePolicy {
    /// Fullscreen click-through layer (desktop-glass shape).
    ///
    /// A surface pinned to all four edges cannot reserve anything — there is no edge left for the
    /// compositor to shrink the desktop towards — so a fullscreen policy states no zone at all.
    Fullscreen,
    /// Fixed-size bottom-anchored layer (dock shape); the size comes from
    /// the hot window chrome at boot and layer-shell configure after.
    BottomFixed {
        /// What the compositor keeps clear for it. See [`ExclusiveZone`].
        reserve: ExclusiveZone,
    },
}

/// What a surface asks the compositor to keep clear for it.
///
/// This is the one property that turns an overlay into a **dock**. A surface that reserves space
/// makes the compositor shrink the usable area for every other window, so a maximised window stops
/// at the dock's edge instead of sliding underneath it. An overlay reserves nothing — it floats over
/// the desktop and displaces nobody — which is why [`None`](Self::None) is the default and why the
/// glass demo and the dock are one runner with one flag between them.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ExclusiveZone {
    /// Displace nothing: the surface floats over whatever is underneath.
    #[default]
    None,
    /// Reserve the surface's own size, on the edge it is anchored to.
    ///
    /// The dock's answer: the surface *is* the reserved space, so it cannot disagree with itself
    /// when the UI resizes.
    SelfSize,
    /// Reserve exactly this many logical px.
    ///
    /// For a surface whose visible height is smaller than its box — a bar with a hidden hover strip
    /// below it, a dock that grows a popup anchor — the reservation is the part the user sees.
    Pixels(u32),
}

impl ExclusiveZone {
    /// The layer-shell value for a surface `height` logical px tall.
    ///
    /// `-1` is the protocol's "reserve nothing", and it is also what a stated `0` means: a zero
    /// reservation is not a request the protocol can express (`0` would be a degenerate zone), so
    /// the two spellings collapse rather than asking the compositor for something meaningless.
    #[must_use]
    pub fn value(self, height: u32) -> i32 {
        let reserved = match self {
            Self::None => 0,
            Self::SelfSize => height,
            Self::Pixels(reserved) => reserved,
        };
        // Zero is not a reservation the protocol can express, and neither is a number wider than the
        // field: both fall to "reserve nothing" rather than to a degenerate zone or a wrapped one.
        match i32::try_from(reserved) {
            Ok(px) if px > 0 => px,
            _ => -1,
        }
    }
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
    // The overlay's glass is the compositor plugin's job, so a demo view must drop its own fake
    // window background or the two double-draw. The readers are the overlay demo views
    // (`prism_only`, `dock`), which is why this is a process variable and not a config field: the
    // value has to be visible to code that runs before this runner returns. Set before any thread
    // starts, so the `set_var` stays on the single-threaded side of the boot.
    std::env::set_var("RIODE_COMPOSITOR_GLASS", "1");
    riode_shared::dev::init_dev_logging(DevConsole::Normal);

    let (runner, boot_size) = boot_image(cfg)?;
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
    // The drag source's door: `wl_data_device_manager` is how a drag leaves this surface. Optional
    // only in theory — a compositor without it cannot accept a drag from any client — so a missing
    // global is a warning and a dead drag button, not a boot failure.
    let (data_device_manager, effect_manager, item_manager) =
        bind_optional(&globals, &qh, cfg.namespace);

    let mut host = OverlayHost::new(HostBoot {
        conn,
        qh,
        registry_state: RegistryState::new(&globals),
        seat_state,
        output_state,
        data_device_manager,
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
        build_engine: Rc::new(engine_for_surface),
        dev: DevSupervisor::new(Box::new(runner)),
    });

    pump(&mut host, &mut event_queue, cfg.namespace)
}

/// The optional globals: the compositor's glass, the shape hint, and the drag source.
///
/// All three are hints on a surface rather than reasons to fail a boot — without the plugin the
/// overlay renders, it just has no refraction — so each missing one is a warning naming the
/// interface, and the surface the app asked for still opens.
#[allow(clippy::type_complexity)]
fn bind_optional(
    globals: &wayland_client::globals::GlobalList,
    qh: &wayland_client::QueueHandle<OverlayHost>,
    namespace: &str,
) -> (
    Option<DataDeviceManagerState>,
    Option<ExtBackgroundEffectManagerV1>,
    Option<RiodeItemManagerV1>,
) {
    let data_device_manager = DataDeviceManagerState::bind(globals, qh)
        .map_err(|e| tracing::warn!("{namespace}: no wl_data_device_manager ({e:?})"))
        .ok();
    let effect_manager = bind_manager(globals, qh)
        .map_err(|e| tracing::warn!("{namespace}: no ext-background-effect-v1 ({e:?})"))
        .ok();
    let item_manager = bind_item_manager(globals, qh)
        .map_err(|e| tracing::warn!("{namespace}: no riode-item-v1 ({e:?})"))
        .ok();
    (data_device_manager, effect_manager, item_manager)
}

/// Builds the UI image once, before the first frame, and reads the size it asked for.
///
/// Blocking on purpose: the first frame already shows the real UI rather than a placeholder, and the
/// boot size comes from that image's chrome because a layer surface has no window to size it.
fn boot_image(cfg: &OverlayConfig) -> Result<(CargoRunner, (u32, u32)), Box<dyn std::error::Error>> {
    // The workspace is a build input, not a guess: an overlay launched from a desktop entry or a
    // systemd unit has `/` as its working directory, and `cargo build` there fails before a pixel is
    // drawn. Ask, and say what to set.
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
        // The log is kept: the error below names it, and a caller that reports the failure must not
        // point at a file this function already deleted. A library does not end the process: the
        // caller decides what a failed dev build means.
        return Err(Box::new(std::io::Error::other(format!(
            "{}: hot-reload boot build failed; log: {}",
            cfg.namespace,
            build_log.display()
        ))));
    }
    let size = boot_size(&runner);
    Ok((runner, size))
}

/// The loop: frame callbacks, configure, hotplug and pointer events all arrive here.
///
/// A timed wait rather than a blocking dispatch, so a rebuild or a monitor does not have to wait for
/// the mouse: between events the loop laps hot reload and opens any surface a newly announced output
/// is owed.
fn pump(
    host: &mut OverlayHost,
    event_queue: &mut wayland_client::EventQueue<OverlayHost>,
    namespace: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        host.open_pending();
        if host.hot_poll() {
            host.boot_present();
        }
        let Some(guard) = event_queue.prepare_read() else {
            event_queue.dispatch_pending(host)?;
            continue;
        };
        match wait_readable(guard.connection_fd(), IDLE_WAIT) {
            Readiness::Readable => {
                guard.read()?;
                event_queue.dispatch_pending(host)?;
            }
            // A quiet desktop and an interrupted wait are the same instruction: lap again. A closed
            // connection is not.
            Readiness::Idle | Readiness::Interrupted => {}
            Readiness::Failed(error) => {
                return Err(format!("{namespace}: the wayland connection is gone: {error}").into());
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

#[cfg(test)]
mod tests {
    use super::ExclusiveZone;

    /// The overlay's answer: `-1` is layer-shell's "reserve nothing", and a surface that reserves
    /// nothing is the whole difference between a glass layer and a dock.
    #[test]
    fn an_overlay_reserves_nothing() {
        assert_eq!(ExclusiveZone::None.value(48), -1);
    }

    /// The dock's answer: the surface is the reserved space, so the zone follows the size the UI
    /// booted at rather than a number somebody has to keep in step.
    #[test]
    fn a_dock_reserves_its_own_height() {
        assert_eq!(ExclusiveZone::SelfSize.value(48), 48);
        assert_eq!(ExclusiveZone::SelfSize.value(120), 120);
    }

    /// A stated reservation is independent of the surface height — the bar whose visible part is
    /// shorter than its box.
    #[test]
    fn a_stated_reservation_ignores_the_surface_size() {
        assert_eq!(ExclusiveZone::Pixels(32).value(200), 32);
    }

    /// Zero is not a reservation the protocol can express, so it collapses to "none" rather than
    /// asking the compositor for a degenerate zone.
    #[test]
    fn a_zero_reservation_is_no_reservation() {
        assert_eq!(ExclusiveZone::Pixels(0).value(48), -1);
        assert_eq!(ExclusiveZone::SelfSize.value(0), -1);
    }
}
