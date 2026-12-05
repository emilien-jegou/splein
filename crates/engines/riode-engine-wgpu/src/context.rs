// Single responsibility: WGPU device, adapter, queue, and swapchain configuration.

use std::sync::Arc;
use std::time::Instant;
use wgpu::{
    Adapter, Backends, CompositeAlphaMode, Device, DeviceDescriptor, Extent3d, Instance,
    InstanceDescriptor, InstanceFlags, PresentMode, Queue, Surface, SurfaceConfiguration, Texture,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};
use winit::window::Window;

use crate::report::{texture_bytes, GpuAllocation};

/// Retained GPU adapter, device, and surface swapchain container.
pub struct WgpuContext {
    /// Instance handle. Kept for allocation reporting (`generate_report`) and
    /// future device sharing; the adapter/device alone cannot enumerate totals.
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
    /// Samples per device pixel. `RIODE_RENDER_SCALE`, clamped to `[0.25, 4]`.
    pub(crate) render_scale: f32,
    /// The reference arm this context booted in, decided once from `RIODE_REFERENCE` and the
    /// override. A *renderer* copies it and may override it per instance (see
    /// `WgpuRenderer::set_reference_mode`); nothing reads a process-wide switch per frame.
    pub(crate) reference: bool,
    /// Size of the persistent target: the window size times `render_scale`.
    pub(crate) target: (u32, u32),
    pub(crate) startup_phases: Vec<riode::app::runner::backend::BackendStartupPhaseTiming>,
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
static INSTANCE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn create_instance() -> (Instance, Backends) {
    let backends = select_backends();
    let _guard = INSTANCE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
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
    // Accommodate weak/older Intel iGPUs by capping requirements to downlevel defaults
    let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());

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

fn pick_present_mode(modes: &[PresentMode]) -> PresentMode {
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
) -> (SurfaceConfiguration, bool) {
    let formats_ready = !caps.formats.is_empty();
    let format = if formats_ready {
        pick_format(&caps.formats)
    } else {
        tracing::warn!("Surface exposed no formats (unmapped window); deferring configure.");
        TextureFormat::Bgra8Unorm
    };
    let present_mode = pick_present_mode(&caps.present_modes);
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
            desired_maximum_frame_latency: 2,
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

/// Supersampling factor applied on top of the density.
///
/// `RIODE_SCALE` decides how many device pixels one logical pixel is worth; this decides how
/// many *samples* one device pixel is worth. They are orthogonal on purpose: a rim that
/// aliases at density 1 is not fixed by rendering the UI bigger, and a UI that must stay its
/// size needs somewhere to put the extra samples.
/// `RIODE_GPU_TIME=0` turns the per-pass timestamp pairs off.
///
/// On by default where the hardware has `Features::TIMESTAMP_QUERY`: it is two writes per pass and
/// no CPU cost, and without it the bench can only say how much GPU time a frame took in total,
/// which is the one number that never says where to look.
fn gpu_time_enabled() -> bool {
    !matches!(
        std::env::var("RIODE_GPU_TIME").as_deref(),
        Ok("0") | Ok("off") | Ok("false")
    )
}

fn render_scale_from_env(reference: bool) -> f32 {
    // Reference mode is native resolution by definition: a probe comparing two schedules must not
    // also be comparing two sample counts.
    if reference {
        return 1.0;
    }
    std::env::var("RIODE_RENDER_SCALE")
        .ok()
        .and_then(|raw| raw.trim().parse::<f32>().ok())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or(1.0, |scale| scale.clamp(0.25, 4.0))
}

/// Whether the renderer runs in reference mode: the conservative arm every equivalence probe
/// compares against.
///
/// The halves are all "do the obvious thing": every pass materialises in a group of its own, the
/// target is native, no layer is retained, no chunk is replayed from the compile cache, and every
/// frame is a full repaint. Individually each is a small kindness to a probe; together they are the
/// only rendering path that makes no claims.
pub(crate) fn reference_mode() -> bool {
    static REFERENCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    match REFERENCE_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => true,
        0 => false,
        _ => *REFERENCE.get_or_init(|| std::env::var_os("RIODE_REFERENCE").is_some()),
    }
}

/// -1 until something forces an arm, then 0 or 1.
static REFERENCE_OVERRIDE: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1);

/// Forces the reference arm on or off for contexts created from now on, ahead of the environment.
///
/// The environment is read once per process, which is the right answer for a *frame* — a picture
/// must not depend on when the variable was consulted — and the wrong one for a probe that has to
/// render both arms. This is the same shape as `WgpuRenderer::set_damage_overlay`, and for the same
/// reason. It sets the *boot* arm only: a renderer copies it and can be flipped on its own with
/// [`WgpuRenderer::set_reference_mode`](crate::WgpuRenderer::set_reference_mode), which is what
/// keeps two renderers in one process from changing each other's mind.
pub fn force_reference_mode(on: bool) {
    REFERENCE_OVERRIDE.store(if on { 1 } else { 0 }, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the damage overlay is on: every region this frame repaints is tinted after the
/// frame is drawn.
///
/// Read from `RIODE_SHOW_DAMAGE` once, like reference mode, so a frame's own picture never
/// depends on when the environment was consulted. A probe turns it on through
/// [`WgpuRenderer::set_damage_overlay`](crate::WgpuRenderer::set_damage_overlay) instead, and
/// that is also the only way to see both arms in one process.
pub(crate) fn damage_overlay_from_env() -> bool {
    static OVERLAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OVERLAY.get_or_init(|| std::env::var_os("RIODE_SHOW_DAMAGE").is_some())
}

/// The render target's size for a window size and a supersampling factor.
pub(crate) fn scaled_target(width: u32, height: u32, render_scale: f32) -> (u32, u32) {
    let scale = if render_scale.is_finite() && render_scale > 0.0 {
        render_scale
    } else {
        1.0
    };
    (
        ((width as f32) * scale).round().max(1.0) as u32,
        ((height as f32) * scale).round().max(1.0) as u32,
    )
}

/// A 1x1 transparent capture, for a group that samples the backdrop where there is none.
fn create_capture_dummy(device: &Device) -> (TextureView, GpuAllocation) {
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
        GpuAllocation::texture(texture_bytes(1, 1, crate::formats::INTERMEDIATE)),
    )
}

/// Creates the persistent scene target and books its GPU bytes.
fn create_targets(
    device: &Device,
    config: &SurfaceConfiguration,
    render_scale: f32,
) -> (Texture, TextureView, GpuAllocation) {
    let (width, height) = scaled_target(config.width, config.height, render_scale);
    let (persistent, persistent_view) = make_persistent(device, width, height);
    let persistent_gpu = book_target(width, height);
    (persistent, persistent_view, persistent_gpu)
}

impl WgpuContext {
    /// Initializes a context that presents into a window winit owns.
    pub async fn init(window: Arc<Window>, width: u32, height: u32) -> Result<Self, String> {
        Self::init_with_target(window, width, height).await
    }

    /// Initializes a context that presents into a surface the *host* owns.
    ///
    /// A layer-shell overlay has no window: it owns a `wl_surface` and a `wl_display`, and wants a
    /// swapchain on them rather than a `winit` event loop driving one. The target is therefore
    /// taken as the raw-handle producer wgpu understands rather than as a window, and the host
    /// keeps ownership of the protocol objects for as long as the surface lives.
    ///
    /// Everything after the surface is the same code as [`Self::init`] — that is the point: one
    /// context, two ways to have a surface.
    pub async fn init_with_target(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        use riode::app::runner::backend::{
            BackendStartupPhase as Phase, BackendStartupPhaseTiming,
        };

        let mut startup_phases = Vec::with_capacity(4);
        let phase_started = Instant::now();
        let (instance, backends) = create_instance();
        let surface = instance
            .create_surface(target)
            .map_err(|e| format!("Failed to create WGPU surface: {e:?}"))?;
        startup_phases.push(BackendStartupPhaseTiming::timed(
            Phase::WgpuInstanceSurface,
            phase_started.elapsed(),
        ));

        let phase_started = Instant::now();
        let adapter = select_best_adapter(&instance, Some(&surface), backends)?;
        let adapter_info = adapter.get_info();
        startup_phases.push(BackendStartupPhaseTiming::timed(
            Phase::AdapterSelection,
            phase_started.elapsed(),
        ));

        let phase_started = Instant::now();
        let (device, queue) = create_device(&adapter).await?;
        let device = Arc::new(device);
        let queue = Arc::new(queue);
        startup_phases.push(BackendStartupPhaseTiming::timed(
            Phase::DeviceRequest,
            phase_started.elapsed(),
        ));

        let phase_started = Instant::now();
        let caps = surface.get_capabilities(&adapter);
        let (config, needs_configure) = surface_configuration(&caps, width, height);
        if !needs_configure {
            surface.configure(&device, &config);
        }
        let reference = reference_mode();
        let render_scale = render_scale_from_env(reference);
        let target = scaled_target(config.width, config.height, render_scale);
        let (persistent, persistent_view, persistent_gpu) =
            create_targets(&device, &config, render_scale);
        let (capture_dummy, capture_dummy_gpu) = create_capture_dummy(&device);
        startup_phases.push(BackendStartupPhaseTiming::timed(
            Phase::SurfaceSetup,
            phase_started.elapsed(),
        ));

        let pipeline_cache = crate::pipeline::PipelineCacheFile::open(&device, &adapter_info);
        let timing = crate::renderer::gpu_time::GpuTiming::new(
            &device,
            &queue,
            device.features(),
            gpu_time_enabled(),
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
        Self::init_headless_with_scale(width, height, render_scale_from_env(reference_mode())).await
    }

    /// The same, with the supersampling factor stated rather than read from the environment.
    ///
    /// `RIODE_RENDER_SCALE` is read once per process, so a probe that wants to compare two
    /// resolve policies in one run cannot get there through the environment. This is that door,
    /// and it is the only one: the scale is a property of the context, so it is passed in when
    /// the context is made.
    pub async fn init_headless_with_scale(
        width: u32,
        height: u32,
        render_scale: f32,
    ) -> Result<Self, String> {
        let (instance, backends) = create_instance();
        let adapter = select_best_adapter(&instance, None, backends)?;
        let adapter_info = adapter.get_info();

        let (device, queue) = create_device(&adapter).await?;
        let device = Arc::new(device);
        let queue = Arc::new(queue);

        let config = headless_configuration(width, height);
        let target = scaled_target(config.width, config.height, render_scale);
        let (persistent, persistent_view, persistent_gpu) =
            create_targets(&device, &config, render_scale);
        let (capture_dummy, capture_dummy_gpu) = create_capture_dummy(&device);
        let pipeline_cache = crate::pipeline::PipelineCacheFile::open(&device, &adapter_info);
        let timing = crate::renderer::gpu_time::GpuTiming::new(
            &device,
            &queue,
            device.features(),
            gpu_time_enabled(),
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
            render_scale,
            reference: reference_mode(),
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
        if !size_changed && !self.needs_configure {
            return;
        }
        if size_changed {
            self.config.width = nw;
            self.config.height = nh;
        }
        if self.needs_configure {
            let _ = self.ensure_configured();
        } else if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
        }
        if size_changed || self.target != target {
            let (persistent, persistent_view) = make_persistent(&self.device, target.0, target.1);
            self.persistent = persistent;
            self.persistent_view = persistent_view;
            self.persistent_gpu = book_target(target.0, target.1);
            self.target = target;
        }
    }

    /// Configures a surface that was left unconfigured at init.
    ///
    /// Returns false while the window still exposes no formats (not mapped).
    /// Also refreshes the format/present/alpha choice from the now-available
    /// capabilities.
    pub(crate) fn ensure_configured(&mut self) -> bool {
        if !self.needs_configure {
            return true;
        }
        let Some(surface) = self.surface.as_ref() else {
            self.needs_configure = false;
            return true;
        };
        let caps = surface.get_capabilities(&self.adapter);
        if caps.formats.is_empty() {
            return false;
        }
        self.config.format = pick_format(&caps.formats);
        self.config.present_mode = pick_present_mode(&caps.present_modes);
        self.config.alpha_mode = pick_alpha_mode(&caps);
        surface.configure(&self.device, &self.config);
        self.needs_configure = false;
        true
    }

    /// GPU device.
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// GPU queue.
    #[must_use]
    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Persistent scene target.
    #[must_use]
    pub fn persistent(&self) -> &Texture {
        &self.persistent
    }

    /// View over the persistent scene target.
    #[must_use]
    pub fn persistent_view(&self) -> &TextureView {
        &self.persistent_view
    }

    /// Retained instance handle (for diagnostics/tests).
    #[must_use]
    pub fn instance(&self) -> &Arc<Instance> {
        &self.instance
    }

    /// Adapter facts (name, backend, device type).
    #[must_use]
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Active surface configuration (physical pixels).
    #[must_use]
    pub fn config(&self) -> &SurfaceConfiguration {
        &self.config
    }

    /// Bytes the persistent target occupies, mirrored in the process total by
    /// `persistent_gpu`. The renderer reports this figure rather than booking
    /// the texture a second time.
    #[must_use]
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
fn book_target(width: u32, height: u32) -> GpuAllocation {
    // The persistent target is always `formats::INTERMEDIATE` (`make_persistent`),
    // independent of the swapchain format.
    GpuAllocation::texture(texture_bytes(width, height, crate::formats::INTERMEDIATE))
}
