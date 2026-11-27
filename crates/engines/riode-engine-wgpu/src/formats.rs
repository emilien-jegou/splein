// Responsibility: The one texture format every intermediate target lives in.

use wgpu::TextureFormat;

/// The format every intermediate lives in: the persistent scene target, a layer's content,
/// its capture pyramid, the ping-pong scratch pair and the scroll scratch.
///
/// Float, for two reasons. A group writes its result once and a later group reads it, so an
/// 8-bit target quantises every fusion boundary; and the format is *not* sRGB-tagged, so the
/// hardware neither decodes on read nor encodes on store. A pass therefore computes and stores
/// linear light, which is what its maths assumes, and exactly one place in the engine converts
/// to a display encoding: the presentation blit, and the readback that mirrors it.
///
/// The peers that stay 8-bit are the ones whose format is decided elsewhere: the swapchain
/// (the surface negotiates it), glyph coverage masks and image uploads.
pub(crate) const INTERMEDIATE: TextureFormat = TextureFormat::Rgba16Float;

/// The format every intermediate target lives in.
///
/// Public because the swapchain format is not it: anything that measures, copies or resolves
/// the scene target has to ask for this rather than the surface's format.
#[must_use]
pub fn intermediate_format() -> TextureFormat {
    INTERMEDIATE
}

/// Whether `format` needs the linear-to-sRGB encode before it reaches a display.
///
/// Not the same question as `format.is_srgb()`: the source is [`INTERMEDIATE`], which carries
/// linear light, so a swapchain that is *not* sRGB-tagged gets no hardware OETF and the shader
/// must encode. An sRGB swapchain encodes on store.
pub(crate) fn encodes_for_display(format: TextureFormat) -> bool {
    !format.is_srgb()
}
