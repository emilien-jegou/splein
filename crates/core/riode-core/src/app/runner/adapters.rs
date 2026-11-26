// Single responsibility: Adapters binding engine damage and app extensions to the backend contract.

use crate::app::extension::AppExtension;
use crate::app::runner::backend::FramePostProcess;
use crate::foundation::DamageRegion;

/// Runs the scanline extension hook across every registered application extension.
pub(super) struct ExtensionScanline<'e> {
    /// Registered application extensions.
    extensions: &'e mut [Box<dyn AppExtension>],
}

impl<'e> ExtensionScanline<'e> {
    /// Wraps the extension list for framebuffer post-processing.
    #[inline(always)]
    pub(super) fn new(extensions: &'e mut [Box<dyn AppExtension>]) -> Self {
        Self { extensions }
    }
}

impl FramePostProcess for ExtensionScanline<'_> {
    fn apply(&mut self, buffer: &mut [u32], damage: &DamageRegion, stride: usize, height: usize) {
        for ext in self.extensions.iter_mut() {
            ext.on_present(buffer, damage, stride, height);
        }
    }
}
