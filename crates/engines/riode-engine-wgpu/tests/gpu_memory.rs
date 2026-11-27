//! Cross-checks the engine's GPU byte accounting against wgpu's own registry
//! counts. Skips (rather than fails) on machines without a usable adapter, so
//! it is safe in CI images with no GPU.

use std::sync::{Arc, Mutex, OnceLock};

use riode_engine_wgpu::process_gpu_bytes;
use riode_engine_wgpu::WgpuContext;
use riode_engine_wgpu::WgpuRenderer;

/// Serializes GPU-creating tests: they compete for the same driver and the
/// process-wide byte total.
fn gpu_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn context() -> Option<WgpuContext> {
    pollster::block_on(WgpuContext::init_headless(640, 480)).ok()
}

/// Live texture objects wgpu has allocated for `backend` so far.
fn wgpu_texture_allocs(instance: &wgpu::Instance, backend: wgpu::Backend) -> usize {
    instance
        .generate_report()
        .map(|global| global.hub_report(backend).textures.num_allocated)
        .unwrap_or(0)
}

#[test]
fn renderer_report_matches_wgpu_registry_counts() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let instance = Arc::clone(&gpu.instance());
    let backend = gpu.adapter_info().backend;

    // Counting starts once the context exists: report counts allocations
    // made from here on, so renderer differences are exactly what it counts.
    let before = wgpu_texture_allocs(&instance, backend);
    let live_before = process_gpu_bytes();
    // The context booked its persistent target before this baseline; the
    // renderer only reports it.
    let target_bytes = gpu.persistent_bytes();

    let renderer = WgpuRenderer::new(gpu);
    let after = wgpu_texture_allocs(&instance, backend);

    // The engine counts the persistent target, the atlas, and the scratch
    // texture; the driver must have seen them too.
    assert!(
        renderer.gpu_memory_report().texture_objects >= (after - before),
        "engine counted {} textures, wgpu saw {} created",
        renderer.gpu_memory_report().texture_objects,
        after - before
    );

    // What this renderer booked must be exactly what the process total grew
    // by: no allocation counted twice, none left unbooked.
    let report = renderer.gpu_memory_report();
    assert_eq!(
        process_gpu_bytes() - live_before,
        report.allocated_bytes - target_bytes,
        "renderer books every byte it allocates"
    );

    // Dropping the renderer must release every byte it booked; the context's
    // target goes with it because the renderer owns the context.
    drop(renderer);
    assert_eq!(
        process_gpu_bytes(),
        live_before - target_bytes,
        "dropping the renderer releases its bookings and the context's target"
    );
}

#[test]
fn context_books_its_persistent_target() {
    let _guard = gpu_guard();
    let live_before = process_gpu_bytes();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let booked = process_gpu_bytes() - live_before;
    // The persistent target is the linear intermediate, not the swapchain's format: a
    // surface format describes the window, and the frame is composited in halves per pixel.
    let expected = riode_engine_wgpu::texture_bytes(
        gpu.config().width,
        gpu.config().height,
        riode_engine_wgpu::intermediate_format(),
    );
    assert_eq!(booked, expected, "context books its own persistent target");
    drop(gpu);
    assert_eq!(process_gpu_bytes(), live_before);
}
