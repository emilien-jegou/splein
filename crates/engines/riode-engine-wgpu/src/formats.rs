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

/// Whether the present blit should dither its 8-bit quantization.
///
/// On by default. Large smooth gradients — a frost over a dark backdrop, a shadow falloff, a long
/// linear ramp — are exactly where an 8-bit swapchain bands, and one LSB of ordered noise is
/// invisible next to a visible band. `RIODE_DITHER=0` turns it off, because "invisible" is the
/// viewer's call and not this function's: the A/B on screen is the argument.
pub(crate) fn dither_enabled() -> bool {
    dither_for(std::env::var("RIODE_DITHER").ok().as_deref())
}

fn dither_for(value: Option<&str>) -> bool {
    !matches!(value, Some("0") | Some("off") | Some("false"))
}

#[cfg(test)]
mod tests {
    use super::dither_for;

    #[test]
    fn dither_is_on_unless_explicitly_switched_off() {
        assert!(dither_for(None));
        assert!(dither_for(Some("1")));
        assert!(dither_for(Some("on")));
        assert!(!dither_for(Some("0")));
        assert!(!dither_for(Some("off")));
        assert!(!dither_for(Some("false")));
    }
}
