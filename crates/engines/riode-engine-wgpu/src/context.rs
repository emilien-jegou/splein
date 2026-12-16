// Single responsibility: WGPU device, adapter, queue, and swapchain configuration.

use std::sync::Arc;
use std::time::Instant;

use crate::texel::{self, Rounding};
use wgpu::{
    Adapter, Backends, CompositeAlphaMode, Device, DeviceDescriptor, Extent3d, Instance,
    InstanceDescriptor, InstanceFlags, PresentMode, Queue, Surface, SurfaceConfiguration, Texture,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};
use winit::window::Window;

use crate::options::{Extent, RenderOptions};
use crate::surface::SurfaceHandles;
use crate::report::{texture_bytes, GpuAllocation, GpuMeter};

/// Retained GPU adapter, device, and surface swapchain container.
pub struct WgpuContext {
    /// The instance every surface, adapter and device below was created from.
    ///
    /// Held rather than dropped after init: a surface belongs to the instance that made it, and a
    /// renderer that kept only the device would be relying on wgpu's internals to keep the parent
    /// alive. Read by the `probe` feature's accessor and by nothing else — a device does not need
    /// it, which is why the field is allowed to be unread in a shipped build.
    #[cfg_attr(
        not(feature = "probe"),
        expect(dead_code, reason = "read through `instance()` under `probe`, held for ownership")
    )]
    pub(crate) instance: Arc<Instance>,
    /// Retained adapter, so a surface whose capabilities were unavailable at
    /// init (window not mapped) can be configured once it is.
    pub(crate) adapter: Adapter,
    pub(crate) device: Arc<Device>,
    pub(crate) queue: Arc<Queue>,
    /// Native window presentation surface. `None` for headless (quad-combine)
    /// contexts, which shade into the persistent target and read back.
    pub(crate) surface: Option<Surface<'static>>,
    pub(crate) config: SurfaceConfiguration,
    pub(crate) adapter_info: wgpu::AdapterInfo,
    pub(crate) persistent: Texture,
    pub(crate) persistent_view: TextureView,
    /// A transparent 1x1 capture, bound by a group that declares `Needs::backdrop` but runs
    /// where no capture exists. It is the difference between "the backdrop is black" and "the
    /// binding is missing", and it keeps one pipeline valid on both paths.
    pub(crate) capture_dummy: TextureView,
    /// Owns `capture_dummy` in the process-wide total. It is one texel, which is exactly why it
    /// went unbooked: small enough to look free, and one per context. Held only for its `Drop`,
    /// so it is never read.
    _capture_dummy_gpu: GpuAllocation,
    /// Owns the persistent target in the process-wide GPU byte total. The
    /// renderer reads the size back from `config` instead of booking again:
    /// one texture, one booking.
    persistent_gpu: GpuAllocation,
    /// This context's GPU ledger. The renderer and every cache it owns book into this one, so a
    /// total describes one renderer rather than the process (`roadmap/architecture.md`).
    meter: Arc<GpuMeter>,
    /// The dials this context booted with — see [`RenderOptions`]. Held, not re-read: a frame's
    /// picture must not depend on when the environment was consulted, and two contexts in one
    /// process may carry different arms.
    pub(crate) options: RenderOptions,
    /// Samples per device pixel, resolved from [`RenderOptions::render_scale`]. Kept beside the
    /// options because it is read per resize and per blit, not once.
    pub(crate) render_scale: f32,
    /// The reference arm this context booted in, copied from the options.
    pub(crate) reference: bool,
    /// Size of the persistent target: the window size times `render_scale`.
    pub(crate) target: (u32, u32),
    pub(crate) startup_phases: Vec<riode_core::app::runner::backend::BackendStartupPhaseTiming>,
    /// True when the window surface was not configured at init because the
    /// adapter exposed no formats yet.
    pub(crate) needs_configure: bool,
    /// The process's pipeline cache: seeded from disk at init, handed to every pipeline the
    /// engine builds, written back when it grows. Disabled — not empty — on a backend without
    /// `Features::PIPELINE_CACHE`.
    pub(crate) pipeline_cache: crate::pipeline::PipelineCacheFile,
    /// Per-pass GPU spans. Disabled — answering `None`, never zero — without
    /// `Features::TIMESTAMP_QUERY`.
    pub(crate) timing: crate::renderer::gpu_time::GpuTiming,
}

fn select_backends() -> Backends {
    match std::env::var("WGPU_BACKEND").as_deref() {
        Ok("vulkan") => Backends::VULKAN,
        Ok("metal") => Backends::METAL,
        Ok("dx12") => Backends::DX12,
        _ => Backends::PRIMARY,
    }
}

/// The Vulkan loader is not thread-safe while it scans the installed ICDs: two threads creating
/// an instance at the same time both `dlopen` the driver and one of them ends up calling through
/// a half-filled table (seen as a SIGSEGV in `loader_scanned_icd_add`, e.g. a test suite opening
/// two contexts in parallel). Instance creation happens once per context and never on the frame
/// path, so serialising it costs nothing and removes the race.
///
/// `parking_lot`, not `std::sync::Mutex`, and not only for the poisoned-guard convenience: a
/// poisoned lock here would mean the *next* context creation panics, which is the frozen-window
/// shape `roadmap/never-crash.md` §2.1 forbids. This lock exists because two threads can race, so
/// it is exactly a lock a panic could leave poisoned.
static INSTANCE_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

fn create_instance() -> (Instance, Backends) {
    let backends = select_backends();
    let _guard = INSTANCE_LOCK.lock();
    // Every field is spelled: wgpu 30 stopped giving `InstanceDescriptor` a `Default`, which is
    // the whole point of it — a new knob is a compile error rather than a silent default.
    let instance = Instance::new(InstanceDescriptor {
        backends,
        flags: InstanceFlags::default() | InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER,
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    (instance, backends)
}

/// Enumerates and scores all available adapters instead of relying on
/// `request_adapter`, which discards valid iGPUs if the window surface
/// has not completed its initial Wayland/X11 configuration.
fn select_best_adapter(
    instance: &Instance,
    surface: Option<&Surface<'_>>,
    backends: Backends,
) -> Result<Adapter, String> {
    let mut adapters: Vec<Adapter> = pollster::block_on(instance.enumerate_adapters(backends));

    if adapters.is_empty() {
        return Err(
            "No Vulkan GPU adapters found on this system.\n\
             If you are on Linux (ThinkPad):\n\
             - Ensure Vulkan drivers are installed: 'sudo apt install mesa-vulkan-drivers' (Debian/Ubuntu) or 'sudo pacman -S vulkan-intel' (Arch)\n\
             - Verify by running 'vulkaninfo' in your terminal."
                .to_string(),
        );
    }

    // Diagnostic logging: inspect everything WGPU sees on this laptop
    for (idx, a) in adapters.iter().enumerate() {
        let info = a.get_info();
        let surface_ok = surface.is_none_or(|s| a.is_surface_supported(s));
        tracing::info!(
            "[wgpu adapter {}] name={:?}, type={:?}, backend={:?}, surface_supported={}",
            idx,
            info.name,
            info.device_type,
            info.backend,
            surface_ok
        );
    }

    // Rank adapters:
    // +1000 if surface is confirmed supported
    // +500 Discrete GPU > +400 Integrated GPU > +300 Virtual GPU > +100 CPU / Software
    adapters.sort_by_key(|a| {
        let info = a.get_info();
        let mut score = 0i32;

        if surface.is_none_or(|s| a.is_surface_supported(s)) {
            score += 1000;
        }

        score += match info.device_type {
            wgpu::DeviceType::DiscreteGpu => 500,
            wgpu::DeviceType::IntegratedGpu => 400,
            wgpu::DeviceType::VirtualGpu => 300,
            wgpu::DeviceType::Cpu => 100,
            wgpu::DeviceType::Other => 50,
        };

        score
    });

    let best = adapters.pop().unwrap();
    tracing::info!(
        adapter = ?best.get_info().name,
        device_type = ?best.get_info().device_type,
        "Selected GPU adapter"
    );

    Ok(best)
}

async fn create_device(adapter: &Adapter) -> Result<(Device, Queue), String> {
    // What the renderer cannot degrade past, stated before a device is asked for anything: an
    // adapter too small for the glyph atlas fails here, naming both numbers, instead of leaving the
    // first glyph to create a texture the device refuses.
    crate::device_limits::atlas_fits(adapter.limits().max_texture_dimension_2d)?;
    // Accommodate weak/older Intel iGPUs by capping requirements to downlevel defaults
    let limits = crate::device_limits::requested(adapter.limits());

    adapter
        .request_device(&DeviceDescriptor {
            label: Some("riode-wgpu-device"),
            // Intersected, so this can only ever narrow what the adapter already has: the
            // cache is worth asking for and never worth failing a start over.
            required_features: adapter.features()
                & (wgpu::Features::PIPELINE_CACHE | wgpu::Features::TIMESTAMP_QUERY),
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        })
        .await
        .map_err(|e| format!("Failed to create GPU device: {e:?}"))
}

fn make_persistent(device: &Device, width: u32, height: u32) -> (Texture, TextureView) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("riode-wgpu-persistent"),
        size: Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: crate::formats::INTERMEDIATE,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    (texture, view)
}

fn pick_format(formats: &[TextureFormat]) -> TextureFormat {
    let picked = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba8Unorm]
        .into_iter()
        .find(|f| formats.contains(f))
        .or_else(|| formats.iter().copied().find(|f| !f.is_srgb()))
        .or_else(|| formats.iter().copied().find(|f| f.is_srgb()))
        .unwrap_or(
            formats
                .first()
                .copied()
                .unwrap_or(TextureFormat::Bgra8Unorm),
        );
    if picked.is_srgb() {
        tracing::info!(
            ?picked,
            "sRGB swapchain: hardware OETF encodes on store (blit passthrough)"
        );
    }
    picked
}

fn pick_alpha_mode(caps: &wgpu::SurfaceCapabilities) -> CompositeAlphaMode {
    if caps
        .alpha_modes
        .contains(&CompositeAlphaMode::PreMultiplied)
    {
        // The blit emits premultiplied color, matching the compositor's
        // expected convention on translucent windows.
        CompositeAlphaMode::PreMultiplied
    } else if caps.alpha_modes.contains(&CompositeAlphaMode::Auto) {
        CompositeAlphaMode::Auto
    } else {
        caps.alpha_modes
            .first()
            .copied()
            .unwrap_or(CompositeAlphaMode::Opaque)
    }
}

fn pick_present_mode(modes: &[PresentMode], choice: crate::options::PresentChoice) -> PresentMode {
    use crate::options::PresentChoice;
    // An asked-for mode wins when the surface offers it; a platform that does not is answered by the
    // default order rather than by failing a start, because the choice is a preference and the
    // surface's list is the fact.
    let asked = match choice {
        PresentChoice::Auto => None,
        PresentChoice::Fifo => Some(PresentMode::Fifo),
        PresentChoice::Mailbox => Some(PresentMode::Mailbox),
        PresentChoice::Immediate => Some(PresentMode::Immediate),
    };
    if let Some(mode) = asked.filter(|mode| modes.contains(mode)) {
        return mode;
    }
    if modes.contains(&PresentMode::Mailbox) {
        PresentMode::Mailbox
    } else if modes.contains(&PresentMode::Fifo) {
        PresentMode::Fifo
    } else if modes.contains(&PresentMode::AutoVsync) {
        PresentMode::AutoVsync
    } else {
        PresentMode::Immediate
    }
}

/// Builds the surface configuration from adapter capabilities.
///
/// Returns `needs_configure = true` when the window is not mapped yet and the
/// capabilities list is empty: the fallback format is kept for pipeline
/// creation, but `surface.configure` is deferred until formats appear.
fn surface_configuration(
    caps: &wgpu::SurfaceCapabilities,
    width: u32,
    height: u32,
    choice: crate::options::PresentChoice,
    frame_latency: u32,
) -> (SurfaceConfiguration, bool) {
    let formats_ready = !caps.formats.is_empty();
    let format = if formats_ready {
        pick_format(&caps.formats)
    } else {
        tracing::warn!("Surface exposed no formats (unmapped window); deferring configure.");
        TextureFormat::Bgra8Unorm
    };
    let present_mode = pick_present_mode(&caps.present_modes, choice);
    let alpha_mode = pick_alpha_mode(caps);
    let mut usage = TextureUsages::RENDER_ATTACHMENT;
    if caps.usages.contains(TextureUsages::COPY_DST) {
        usage |= TextureUsages::COPY_DST;
    }
    tracing::info!(
        mode = ?present_mode,
        available = ?caps.present_modes,
        format = ?format,
        "riode-wgpu swapchain configured",
    );
    (
        SurfaceConfiguration {
            usage,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: frame_latency,
            color_space: wgpu::SurfaceColorSpace::Srgb,
        },
        !formats_ready,
    )
}

fn headless_configuration(width: u32, height: u32) -> SurfaceConfiguration {
    SurfaceConfiguration {
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_DST,
        format: TextureFormat::Rgba8Unorm,
        width: width.max(1),
        height: height.max(1),
        present_mode: PresentMode::Fifo,
        alpha_mode: CompositeAlphaMode::Auto,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
        color_space: wgpu::SurfaceColorSpace::Srgb,
    }
}

/// The render target's size for a window size and a supersampling factor.
pub(crate) fn scaled_target(width: u32, height: u32, render_scale: f32) -> (u32, u32) {
    let scale = if render_scale.is_finite() && render_scale > 0.0 {
        render_scale
    } else {
        1.0
    };
    (
        texel::offset((width as f32) * scale, Rounding::Nearest).max(1),
        texel::offset((height as f32) * scale, Rounding::Nearest).max(1),
    )
}

/// A 1x1 transparent capture, for a group that samples the backdrop where there is none.
fn create_capture_dummy(device: &Device, meter: &Arc<GpuMeter>) -> (TextureView, GpuAllocation) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("riode-capture-dummy"),
        size: Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: crate::formats::INTERMEDIATE,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    (
        view,
        GpuAllocation::texture(meter, texture_bytes(1, 1, crate::formats::INTERMEDIATE)),
    )
}

/// Creates the persistent scene target and books its GPU bytes.
fn create_targets(
    device: &Device,
    config: &SurfaceConfiguration,
    render_scale: f32,
    meter: &Arc<GpuMeter>,
) -> (Texture, TextureView, GpuAllocation) {
    let (width, height) = scaled_target(config.width, config.height, render_scale);
    let (persistent, persistent_view) = make_persistent(device, width, height);
    let persistent_gpu = book_target(meter, width, height);
    (persistent, persistent_view, persistent_gpu)
}

/// What the four timed startup phases hand back, before the renderer exists.
///
/// One named value rather than a seven-tuple: every field is a fact the tail of
/// [`WgpuContext::init_target`] reads by name, and the phase timings travel with the objects they
/// timed.
struct SurfaceStartup {
    instance: Instance,
    adapter: Adapter,
    adapter_info: wgpu::AdapterInfo,
    device: Arc<Device>,
    queue: Arc<Queue>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    needs_configure: bool,
    phases: Vec<riode_core::app::runner::backend::BackendStartupPhaseTiming>,
}

/// The four phases a presented context needs, each timed into the startup report: instance and
/// surface, adapter selection, device request, swapchain setup.
///
/// Split out of [`WgpuContext::init_target`] so that the swapchain's own quirks (a window that is
/// not mapped yet exposes no formats) stay in one readable block instead of at the top of a door
/// whose real subject is the dials.
async fn surface_startup(
    target: impl SurfaceHandles,
    extent: Extent,
    choice: crate::options::PresentChoice,
    frame_latency: u32,
) -> Result<SurfaceStartup, String> {
    let (width, height) = (extent.width, extent.height);
    use riode_core::app::runner::backend::{
        BackendStartupPhase as Phase, BackendStartupPhaseTiming,
    };

    let mut phases = Vec::with_capacity(4);
    let phase_started = Instant::now();
    let (instance, backends) = create_instance();
    let surface = instance
        .create_surface(target)
        .map_err(|e| format!("Failed to create WGPU surface: {e:?}"))?;
    phases.push(BackendStartupPhaseTiming::timed(
        Phase::WgpuInstanceSurface,
        phase_started.elapsed(),
    ));

    let phase_started = Instant::now();
    let adapter = select_best_adapter(&instance, Some(&surface), backends)?;
    let adapter_info = adapter.get_info();
    phases.push(BackendStartupPhaseTiming::timed(
        Phase::AdapterSelection,
        phase_started.elapsed(),
    ));

    let phase_started = Instant::now();
    let (device, queue) = create_device(&adapter).await?;
    let device = Arc::new(device);
    let queue = Arc::new(queue);
    phases.push(BackendStartupPhaseTiming::timed(
        Phase::DeviceRequest,
        phase_started.elapsed(),
    ));

    let phase_started = Instant::now();
    let caps = surface.get_capabilities(&adapter);
    let (config, needs_configure) =
        surface_configuration(&caps, width, height, choice, frame_latency);
    if !needs_configure {
        surface.configure(&device, &config);
    }
    phases.push(BackendStartupPhaseTiming::timed(
        Phase::SurfaceSetup,
        phase_started.elapsed(),
    ));

    Ok(SurfaceStartup {
        instance,
        adapter,
        adapter_info,
        device,
        queue,
        surface,
        config,
        needs_configure,
        phases,
    })
}

impl WgpuContext {
    /// Initializes a context that presents into a window winit owns, with the default dials.
    ///
    /// A host that wants the environment's dials (a developer's `RIODE_SCALE=2`) calls
    /// [`Self::init_target`] with [`RenderOptions::from_env`]; the render path itself never reads
    /// the environment. A window produces the two handles a surface is made from, so that door
    /// takes it too — there is no window-typed twin to keep in step.
    pub async fn init(window: Arc<Window>, width: u32, height: u32) -> Result<Self, String> {
        Self::init_target(window, Extent::new(width, height), RenderOptions::default()).await
    }

    /// Initializes a context that presents into a surface the *host* owns.
    ///
    /// A layer-shell overlay has no window: it owns a `wl_surface` and a `wl_display`, and wants a
    /// swapchain on them rather than a `winit` event loop driving one. So the door takes a
    /// [`SurfaceHandles`] producer rather than a window, and the host keeps ownership of the
    /// protocol objects for as long as the surface lives. Nothing about this signature names the
    /// protocol: a platform crate describes its surface with `raw-window-handle` and shuts the
    /// rasterizer out of its own manifest.
    ///
    /// Everything after the surface is the same code as [`Self::init`] — that is the point: one
    /// context, two ways to have a surface.
    pub async fn init_with_target(
        target: impl SurfaceHandles,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::init_target(target, Extent::new(width, height), RenderOptions::default()).await
    }

    /// The same, with the dials stated — the door a host bootstrap takes.
    ///
    /// The size arrives as one [`Extent`] rather than as two numbers because this door also carries
    /// the dials: four positional parameters would put the dials' meaning at a position no reader
    /// can name (`cargo lint`, `shorthand-arity`).
    pub async fn init_target(
        target: impl SurfaceHandles,
        extent: Extent,
        options: RenderOptions,
    ) -> Result<Self, String> {
        let SurfaceStartup {
            instance,
            adapter,
            adapter_info,
            device,
            queue,
            surface,
            config,
            needs_configure,
            phases: startup_phases,
        } = surface_startup(target, extent, options.present_mode, options.frame_latency).await?;

        let reference = options.reference;
        let render_scale = options.render_scale;
        let target = scaled_target(config.width, config.height, render_scale);
        let meter = Arc::new(GpuMeter::new());
        let (persistent, persistent_view, persistent_gpu) =
            create_targets(&device, &config, render_scale, &meter);
        let (capture_dummy, capture_dummy_gpu) = create_capture_dummy(&device, &meter);

        let pipeline_cache =
            crate::pipeline::PipelineCacheFile::open(&device, &adapter_info, &options.pipeline_cache);
        let timing = crate::renderer::gpu_time::GpuTiming::new(
            &device,
            &queue,
            device.features(),
            options.gpu_time,
        );
        Ok(Self {
            instance: Arc::new(instance),
            adapter,
            device,
            queue,
            surface: Some(surface),
            config,
            adapter_info,
            persistent,
            persistent_view,
            capture_dummy,
            _capture_dummy_gpu: capture_dummy_gpu,
            persistent_gpu,
            meter,
            options,
            render_scale,
            reference,
            target,
            startup_phases,
            needs_configure,
            pipeline_cache,
            timing,
        })
    }

    /// Initializes a headless GPU context: adapter + device with no window surface.
    pub async fn init_headless(width: u32, height: u32) -> Result<Self, String> {
        Self::headless(Extent::new(width, height), RenderOptions::default()).await
    }

    /// The same, with one dial stated — the supersampling factor.
    ///
    /// A probe comparing two resolve policies in one run cannot get there through the
    /// environment: the scale is a property of the context, so it is passed in when the context
    /// is made. Kept beside [`Self::headless`] because it is the only dial a headless probe
    /// usually wants.
    pub async fn init_headless_with_scale(
        width: u32,
        height: u32,
        render_scale: f32,
    ) -> Result<Self, String> {
        let options = RenderOptions {
            render_scale,
            ..RenderOptions::default()
        };
        Self::headless(Extent::new(width, height), options).await
    }

    /// A headless context with the dials stated — `Extent` for the reason [`Self::init_target`] has
    /// it: one fact, stated once, so that this door stays at two arguments.
    pub async fn headless(extent: Extent, options: RenderOptions) -> Result<Self, String> {
        let (width, height) = (extent.width, extent.height);
        let (instance, backends) = create_instance();
        let adapter = select_best_adapter(&instance, None, backends)?;
        let adapter_info = adapter.get_info();

        let (device, queue) = create_device(&adapter).await?;
        let device = Arc::new(device);
        let queue = Arc::new(queue);

        let config = headless_configuration(width, height);
        let reference = options.reference;
        let render_scale = options.render_scale;
        let target = scaled_target(config.width, config.height, render_scale);
        let meter = Arc::new(GpuMeter::new());
        let (persistent, persistent_view, persistent_gpu) =
            create_targets(&device, &config, render_scale, &meter);
        let (capture_dummy, capture_dummy_gpu) = create_capture_dummy(&device, &meter);
        let pipeline_cache =
            crate::pipeline::PipelineCacheFile::open(&device, &adapter_info, &options.pipeline_cache);
        let timing = crate::renderer::gpu_time::GpuTiming::new(
            &device,
            &queue,
            device.features(),
            options.gpu_time,
        );

        Ok(Self {
            instance: Arc::new(instance),
            adapter,
            device,
            queue,
            surface: None,
            config,
            adapter_info,
            persistent,
            persistent_view,
            capture_dummy,
            _capture_dummy_gpu: capture_dummy_gpu,
            persistent_gpu,
            meter,
            options,
            render_scale,
            reference,
            target,
            startup_phases: Vec::new(),
            needs_configure: false,
            pipeline_cache,
            timing,
        })
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        let (nw, nh) = (width.max(1), height.max(1));
        let size_changed = self.config.width != nw || self.config.height != nh;
        let target = scaled_target(nw, nh, self.render_scale);
        if !size_changed {
            return;
        }
        if size_changed {
            self.config.width = nw;
            self.config.height = nh;
        }
        if size_changed || self.target != target {
            let (persistent, persistent_view) = make_persistent(&self.device, target.0, target.1);
            self.persistent = persistent;
            self.persistent_view = persistent_view;
            self.persistent_gpu = book_target(&self.meter, target.0, target.1);
            self.target = target;
        }
    }

    /// Configures the given surface, and refreshes the format/present/alpha choice from the
    /// capabilities that are available *now*.
    ///
    /// Takes the surface rather than reading `self.surface`: the swapchain belongs to whoever
    /// presents ([`crate::renderer::Presenting`]), and passing it in is what lets the deferred
    /// configuration — a window that was not mapped at init — run without the context owning a
    /// second copy of the same window.
    ///
    /// Returns false while the window still exposes no formats.
    pub(crate) fn configure_surface(&mut self, surface: &Surface<'static>) -> bool {
        if !self.needs_configure {
            return true;
        }
        let caps = surface.get_capabilities(&self.adapter);
        if caps.formats.is_empty() {
            return false;
        }
        self.config.format = pick_format(&caps.formats);
        self.config.present_mode = pick_present_mode(&caps.present_modes, self.options.present_mode);
        self.config.alpha_mode = pick_alpha_mode(&caps);
        surface.configure(&self.device, &self.config);
        self.needs_configure = false;
        true
    }

    /// The dials this context booted with.
    #[must_use]
    pub fn options(&self) -> &RenderOptions {
        &self.options
    }

    // The raw device chain: `probe` only (`roadmap/audit.md` H10).
    //
    // These four are the renderer's own plumbing handed out as an API — a caller reaches the
    // textures, the caches and the instance two steps away, and the engine can no longer say what
    // its GPU state is. A *probe* needs them for real (a raster replica, a memory census); an app
    // that renders does not, so the feature is off by default and a build without it has no way to
    // name a device at all. The purpose-named facts below (`persistent_bytes`,
    // `pipeline_cache_seeded_bytes`, `options`) stay ungated: they answer a question instead of
    // handing over the machine.

    /// GPU device. `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// GPU queue. `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Persistent scene target. `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn persistent(&self) -> &Texture {
        &self.persistent
    }

    /// View over the persistent scene target. `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn persistent_view(&self) -> &TextureView {
        &self.persistent_view
    }

    /// Retained instance handle. `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn instance(&self) -> &Arc<Instance> {
        &self.instance
    }

    /// Adapter facts (name, backend, device type). `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Active surface configuration (physical pixels). `probe` only.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn config(&self) -> &SurfaceConfiguration {
        &self.config
    }

    /// This context's GPU ledger.
    ///
    /// Ungated, unlike the device accessors: a caller asking what this renderer has allocated is
    /// asking about the engine, not borrowing its device.
    #[must_use]
    pub fn meter(&self) -> &Arc<GpuMeter> {
        &self.meter
    }

    /// Bytes the persistent target occupies, mirrored in this renderer's ledger by
    /// `persistent_gpu`. The renderer reports this figure rather than booking the texture a second
    /// time.
    pub fn persistent_bytes(&self) -> u64 {
        self.persistent_gpu.bytes()
    }

    /// Bytes the pipeline cache was seeded with at start.
    ///
    /// `None` means the backend has no `Features::PIPELINE_CACHE` — the distinction the disk half
    /// of II.6 needs, since a cold cache and an unsupported one both compile everything, and only
    /// one of them is worth a bench row.
    #[must_use]
    pub fn pipeline_cache_seeded_bytes(&self) -> Option<u64> {
        self.pipeline_cache.seeded_bytes()
    }

    /// Whether this adapter measures per-pass GPU time.
    ///
    /// Same distinction as the pipeline cache: an unsupported adapter answers `None` in
    /// `RendererCounters::gpu_ns` for the same reason a `0` would be wrong — "not measured" and
    /// "took no time" are different facts, and the bench column reports the first.
    #[must_use]
    pub fn gpu_time_supported(&self) -> bool {
        self.timing.enabled()
    }

    /// The file the pipeline cache is written back to, when there is one.
    #[must_use]
    pub fn pipeline_cache_path(&self) -> Option<&std::path::Path> {
        self.pipeline_cache.path()
    }

    /// Writes the pipeline cache back if it grew since the last write.
    ///
    /// Every frame calls this from the render path; a caller that drives the device without going
    /// through `render_scene` has to ask, which is what the pipeline-cache probe does.
    pub fn flush_pipeline_cache(&self) {
        self.pipeline_cache.flush();
    }
}

/// Books a target of the given size. A replacement booking releases the previous one when it
/// is assigned over it.
fn book_target(meter: &Arc<GpuMeter>, width: u32, height: u32) -> GpuAllocation {
    // The persistent target is always `formats::INTERMEDIATE` (`make_persistent`),
    // independent of the swapchain format.
    GpuAllocation::texture(meter, texture_bytes(width, height, crate::formats::INTERMEDIATE))
}
