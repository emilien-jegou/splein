// Responsibility: Opening a surface a view declared, and a popup a view asked for.

//! Two doors, one shape.
//!
//! A window is opened on the next screen its policy wants; a popup is opened on the screen its parent
//! already covers, placed against an anchor in the parent's coordinates. Both end in the same place —
//! [`Client::install`](super::client::Client) registers the surface, its hints and its declaration —
//! which is why the two live together: they differ in where they land, not in what they make.
//!
//! Neither reads the loop. A size comes from `WindowOptions`, a placement from `PopupRequest`, and
//! nothing here needs the sink: what the loop has to hear arrives as a configure, later.

use std::sync::Arc;

use riode_core::app::popup::PopupRequest;
use riode_core::app::surface::Surface;
use riode_core::app::window::{WindowId, WindowOptions};

use super::client::Client;
use super::config::SurfacePolicy;
use super::create::{self, LayerBoot};
use super::place::{place, Anchor};

/// The rate an output refreshes at, in millihertz, as its current mode states it.
///
/// `None` rather than zero for an output that announced no mode: a frame budget that guessed would
/// either spin or sleep through a refresh, and core defaults sensibly when it hears nothing.
fn refresh_of(info: &smithay_client_toolkit::output::OutputInfo) -> Option<u32> {
    let current = info.modes.iter().find(|mode| mode.current)?;
    u32::try_from(current.refresh_rate).ok().filter(|rate| *rate > 0)
}

impl Client {
    /// Opens one declared surface, on the next screen the policy wants.
    ///
    /// Answers `None` when the platform refuses one, which for this host means the policy has no
    /// screen left to cover: `FirstOutput` with a surface already open, or `EveryOutput` with fewer
    /// outputs announced than surfaces asked for.
    pub(crate) fn open(
        &mut self,
        window: WindowId,
        options: &WindowOptions,
    ) -> Option<Arc<dyn Surface>> {
        let output = self.next_output()?;
        let scale = self
            .output
            .info(&output)
            .map_or(1, |info| info.scale_factor);
        let refresh = self.output.info(&output).and_then(|info| refresh_of(&info));
        let boot = LayerBoot {
            compositor: &self.compositor,
            layer_shell: &self.layer_shell,
            qh: &self.qh,
            display: &self.display,
            namespace: &self.config.namespace,
            output: Some(&output),
            scale,
            refresh,
            interactive: self.config.interactive,
            redraw: Arc::clone(&self.redraw),
        };
        let layer = match self.config.surface {
            SurfacePolicy::Fullscreen => create::overlay(&boot),
            SurfacePolicy::BottomFixed { reserve } => {
                create::dock(&boot, (options.width, options.height), reserve)
            }
        };
        Some(self.install(layer, window, Some(output), None))
    }

    /// Opens a popup against its parent's anchor, on the screen the parent covers.
    pub(crate) fn open_popup(&mut self, request: &PopupRequest) -> Option<Arc<dyn Surface>> {
        let (parent_id, output, parent_logical, parent_scale) = {
            let parent = self
                .surfaces
                .values()
                .find(|presented| !presented.is_popup() && presented.window == request.parent)?;
            let scale = self
                .output
                .info(parent.output.as_ref()?)
                .map_or(1, |info| info.scale_factor);
            (
                parent.handle.state().id(),
                parent.output.clone()?,
                parent.logical,
                scale,
            )
        };
        let shared = self.output.info(&output)?;
        // A surface is positioned against its *output*, and a popup's anchor is in the parent's
        // coordinates: the two only agree when the output's logical size is known.
        let screen = shared.logical_size?;
        let screen = (
            super::px::scalar(f64::from(screen.0)),
            super::px::scalar(f64::from(screen.1)),
        );
        let parent_size = (
            super::px::scalar(f64::from(parent_logical.0)),
            super::px::scalar(f64::from(parent_logical.1)),
        );
        let origin = Anchor::origin(self.config.surface, screen, parent_size);
        let anchor = Anchor::resolve(request.anchor, origin, parent_size);
        let placement = place(anchor, request.side, request.offset, request.size);
        let boot = LayerBoot {
            compositor: &self.compositor,
            layer_shell: &self.layer_shell,
            qh: &self.qh,
            display: &self.display,
            namespace: &self.config.namespace,
            output: Some(&output),
            scale: parent_scale,
            refresh: refresh_of(&shared),
            interactive: true,
            redraw: Arc::clone(&self.redraw),
        };
        let layer = create::popup(&boot, placement, request.grab);
        Some(self.install(layer, request.parent, Some(output), Some(parent_id)))
    }
}
