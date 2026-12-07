// Responsibility: How a node's interior reacts while its render box changes size.
// Responsibility: Media content fitting and scaling modes (object-fit / BoxFit alternative).

/// Who owns a node's render box while it is away from its flow box.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RenderDriver {
    /// The render box springs toward the flow box.
    #[default]
    Auto,
    /// A pointer or gesture writes the render box directly, ignoring the flow box.
    ///
    /// This is what makes drag simple: the held node stops following layout, siblings
    /// keep springing to their own flow boxes, and release hands the pointer's velocity
    /// to the spring. No dragged flag, no stride compensation.
    Pointer,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    /// Scale proportionally to fill container; anchors top-left and crops bottom or right on overflow (Default).
    #[default]
    Cover,
    /// Scale proportionally to fill container; centered crop.
    CenterCrop,
    /// Scale proportionally to fit entirely inside container without cropping.
    Contain,
    /// Stretch to fill container ignoring aspect ratio.
    Fill,
    /// Native 1:1 pixel scale, cropped by container.
    None,
}

impl From<&str> for ImageFit {
    /// The run-time door (`fit={stored_string}`), not an authoring literal — the attribute's
    /// spelling is lowered at compile time. So it degrades rather than panicking, and it says so
    /// once instead of answering `cover` in silence, which is the third fallback policy
    /// `never-crash.md` §5.6 forbids.
    fn from(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "cover" | "crop" => ImageFit::Cover,
            "center-crop" | "center" => ImageFit::CenterCrop,
            "contain" => ImageFit::Contain,
            "fill" | "stretch" => ImageFit::Fill,
            "none" | "native" => ImageFit::None,
            other => {
                crate::foundation::conversions::warn_once(&format!(
                    "riode: `{other}` is not an image fit (cover, contain, fill, none): the default was used instead"
                ));
                ImageFit::Cover
            }
        }
    }
}

crate::impl_from_string_via_str!(ImageFit);
