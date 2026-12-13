// Responsibility: Proves the surface seam answers without a window — a fake surface, and what the loop asks it.

use super::imports::*;
use super::pacing::{compute_target_interval, FpsLimit};

/// A surface with no window, no device and no compositor.
///
/// Everything the seam promises is answered from fields: if the loop asked a window anything the trait
/// does not carry, this type could not compile — which is the point of writing it down.
pub(super) struct FakeSurface {
    id: SurfaceId,
    refresh: Option<u32>,
    /// Atomics rather than `Cell`: the seam is `Send + Sync`, so a surface a test fakes has to be
    /// shareable between threads exactly as a real one is.
    ime_allowed: std::sync::atomic::AtomicBool,
    ime_area: std::sync::Mutex<Option<[f32; 4]>>,
}

impl FakeSurface {
    pub(super) fn new(refresh: Option<u32>) -> Self {
        Self {
            id: SurfaceId::next(),
            refresh,
            ime_allowed: std::sync::atomic::AtomicBool::new(false),
            ime_area: std::sync::Mutex::new(None),
        }
    }
}

impl HasWindowHandle for FakeSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // Honest: this surface has no handle. The seam still asks for one, because a rasterizer
        // would, and that it can answer "no" is what makes the trait object-safe.
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for FakeSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl Surface for FakeSurface {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn scale_factor(&self) -> f64 {
        2.0
    }

    fn size(&self) -> (u32, u32) {
        (800, 600)
    }

    fn refresh_rate_millihertz(&self) -> Option<u32> {
        self.refresh
    }

    fn request_redraw(&self) {}

    fn set_visible(&self, _visible: bool) {}

    fn set_cursor(&self, _cursor: CursorIcon) {}

    fn is_visible(&self) -> Option<bool> {
        Some(true)
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.ime_allowed
            .store(allowed, std::sync::atomic::Ordering::Relaxed);
    }

    fn set_ime_area(&self, area: [f32; 4]) {
        if let Ok(mut slot) = self.ime_area.lock() {
            *slot = Some(area);
        }
    }
}

#[test]
fn a_route_id_is_never_reused() {
    let first = FakeSurface::new(None).id();
    let second = FakeSurface::new(None).id();

    assert_ne!(first, second, "two surfaces cannot share a route");
    assert!(second > first, "ids are allocated in order, so a log reads");
}

#[test]
fn pacing_reads_the_surfaces_refresh_rate() {
    let sixty = FakeSurface::new(Some(60_000));
    let interval = compute_target_interval(FpsLimit::Auto, &sixty).expect("60 Hz is a budget");
    assert!(
        (interval.as_secs_f64() - 1.0 / 60.0).abs() < 1e-6,
        "a 60 Hz output paces at 60 Hz, got {interval:?}"
    );

    // A host that cannot say is paced at the default rather than at zero.
    let unknown = FakeSurface::new(None);
    let interval = compute_target_interval(FpsLimit::Auto, &unknown).expect("a fallback budget");
    assert!(
        (interval.as_secs_f64() - 1.0 / 240.0).abs() < 1e-6,
        "an unknown rate falls back to 240 Hz, got {interval:?}"
    );

    assert!(
        compute_target_interval(FpsLimit::Uncapped, &unknown).is_none(),
        "an uncapped window has no budget"
    );
}

#[test]
fn the_ime_questions_reach_the_surface_and_not_a_window() {
    let surface = FakeSurface::new(None);
    surface.set_ime_allowed(true);
    surface.set_ime_area([1.0, 2.0, 3.0, 4.0]);

    assert!(surface.ime_allowed.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(
        surface.ime_area.lock().ok().as_deref(),
        Some(&Some([1.0, 2.0, 3.0, 4.0]))
    );
    assert_eq!(surface.is_visible(), Some(true));
}
