// Single responsibility: Pluggable application extension trait contracts.

use crate::app::painter::OverlayPainter;
use crate::app::runner::backend::BackendStartupPhaseTiming;
use crate::app::runner::BackendStartupInfo;
use crate::foundation::{Color, ResolvedRect};
use crate::runtime::{Engine, FrameDiagnostics};
use std::time::Duration;

#[cfg(feature = "desktop")]
use crate::app::input::InputEvent;

/// Presentation capabilities an overlay must adapt itself to.
#[derive(Copy, Clone, Debug)]
pub struct OverlayCaps {
    /// Human-readable backend tag, e.g. `"GPU"`.
    pub backend: &'static str,
    /// Full window bounds in scene coordinates, for overlay framing and damage.
    pub viewport: ResolvedRect,
    /// Window clear color, so overlays can pick contrasting colors (e.g. light
    /// vs dark progress bars) without engine access in `render_overlay`.
    pub background: Color,
}

/// Extension hooks for events, telemetry, scene overlays, and presentation.
pub trait AppExtension {
    /// Reports elapsed time for one synchronous application-startup phase.
    fn on_startup_phase(&mut self, _phase: StartupPhase, _elapsed: Duration) {}

    /// Receives backend/device facts once the presentation backend has started.
    fn on_backend_startup(&mut self, _info: &BackendStartupInfo) {}

    /// Receives optional backend initialization subphase timings.
    fn on_backend_startup_phase(&mut self, _timing: BackendStartupPhaseTiming) {}

    /// Requests a full rebuild through an extension-owned reload mechanism.
    /// Returns true when the request was handled.
    fn on_console_reload(&mut self) -> bool {
        false
    }

    /// Handles native window input events; returns true if redraw requested.
    /// Desktop-only: headless embedders drive `Engine` directly.
    #[cfg(feature = "desktop")]
    fn on_event(&mut self, _event: &InputEvent) -> bool {
        false
    }
    /// Runs before each frame with engine access; returns true if redraw requested.
    fn on_update(&mut self, _engine: &mut Engine) -> bool {
        false
    }
    /// Observes the live surface each frame with engine access. The hot-reload
    /// host uses this to dress a hidden boot window (size/visibility) once the
    /// first UI library loads; surface-less embedders never call it.
    #[cfg(feature = "desktop")]
    fn on_window(&mut self, _surface: &dyn crate::app::surface::Surface, _engine: &mut Engine) {}

    /// Observes telemetry snapshot for an executed frame.
    fn on_frame(&mut self, _diagnostics: &FrameDiagnostics) {}

    /// Requests that the desktop app event loop exit after the current frame.
    fn should_exit(&self) -> bool {
        false
    }

    /// Polled during idle intervals; returns true if redraw requested.
    fn on_idle(&mut self) -> bool {
        false
    }

    /// Injects declarative overlay drawing into the frame display list.
    fn render_overlay(
        &mut self,
        _paint: &mut OverlayPainter<'_>,
        _caps: &OverlayCaps,
        _diagnostics: &FrameDiagnostics,
    ) {
    }

    /// Damaged screen bounds requested by extension overlay.
    fn overlay_damage(&self) -> Option<ResolvedRect> {
        None
    }
}

/// Stable application initialization boundaries, before the event loop starts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartupPhase {
    Logging,
    Window,
    UiBuild,
    Backend,
    HotReload,
}
