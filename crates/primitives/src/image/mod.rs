// Responsibility: First-class declarative builder for raster images with object-fit scaling.

pub use crate::property_syntax::sizes::*;

/// Literal syntax macro for the image `fit` property.
#[doc(hidden)]
pub mod fit {
    pub use crate::__riode_img_fit_prop as __prop;
}

#[doc(hidden)]
pub mod margin {
    pub use crate::__riode_img_margin_prop as __prop;
}

#[doc(hidden)]
pub mod tint {
    pub use crate::__riode_img_tint_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_img_fit_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            enum {
                "fit",
                "Use `cover`, `center-crop`, `contain`, `fill`, or `none`.",
                "cover" => ::riode::foundation::ImageFit::Cover,
                "crop" => ::riode::foundation::ImageFit::Cover,
                "center-crop" => ::riode::foundation::ImageFit::CenterCrop,
                "center" => ::riode::foundation::ImageFit::CenterCrop,
                "contain" => ::riode::foundation::ImageFit::Contain,
                "fill" => ::riode::foundation::ImageFit::Fill,
                "stretch" => ::riode::foundation::ImageFit::Fill,
                "none" => ::riode::foundation::ImageFit::None,
                "native" => ::riode::foundation::ImageFit::None,
                ; $value
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_img_tint_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            color {
                "tint",
                ::riode::foundation::Color::hex,
                ::riode::foundation::Color::rgba,
                ; $value
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_img_margin_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            box_spacing { "margin", ::riode::foundation::Margin, ; $value }
        }
    };
}

pub use riode_primitives_image_task::{ImageTask, IMAGE_KIND};

// The tag is unconditional; its pipeline is not. A build that never decodes a picture links no
// decoder, and `load_asset` — the call the macro emits — is the name that says so.
#[cfg(feature = "image")]
mod bake;
#[cfg(feature = "image")]
mod load;
#[cfg(feature = "image")]
mod decode;

/// Loads a baked image artifact, falling back to the build-time source when the baker has not run.
#[cfg(feature = "image")]
pub use load::load_asset;
/// The Maio processor behind `image:rasterize`: resized, premultiplied RGBA8.
#[cfg(feature = "image")]
pub use bake::{register_processors, ImageProcessor};
/// Decoding bytes to the shared source, under `ImageLimits` — the caps a caller with bytes of its
/// own applies. No socket is opened here: the fetch that produces those bytes is the app crate's
/// (`riode::image::fetch_image`), because a vocabulary that can reach the network is a vocabulary a
/// peer crate cannot opt out of.
#[cfg(feature = "image")]
pub use decode::{decode_animation, decode_image, ImageLimits};

use crate::config::ImageConfig;
use riode_core::dsl::primitive::PrimitiveProps;
use riode_core::foundation::{Color, ImageFit};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::scene::image::ImageSource;
use riode_core::tree::binding::{DynamicBindings, PrimitivePaint};
use riode_core::tree::PrimitiveDirt;
use std::rc::Rc;

mod animation;
mod data;
mod live;

pub use animation::{AnimatedImage, Animation, FLOOR_DELAY, Frame, MIN_DELAY, use_animation};
pub use data::ImageData;
use riode_core::tree::PrimitiveAdapter;
use riode_primitives_macros::LeafElement;

/// One live write onto the image's config: a fit or a tint that came from a signal, a producer or a
/// provider read rather than from a value.
///
/// A static value lands in the field it belongs to and costs nothing; a live one is kept here and
/// [`ImageElement::into_leaf`] installs the single binding that restates the config each drain. The
/// shape is the vector leaf's `VectorWrite` on purpose — one pattern for the two replacement leaves
/// means the second one cannot be the one somebody forgot to give a drain.
#[derive(Clone)]
pub(crate) struct ImageWrite {
    apply: Rc<dyn Fn(&mut ImageConfig)>,
}

#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core, tag)]
pub struct ImageElement {
    pub props: PrimitiveProps,
    #[prop(default = None)]
    pub source: Option<ImageData>,
    #[prop(default = ImageFit::Cover)]
    pub fit: ImageFit,
    /// The colour this image is modulated by: `tint=0x9CA3AF` makes one monochrome SVG serve every
    /// state a control has. White is the identity.
    #[prop(default = Color::WHITE)]
    pub tint: Color,
    /// The writes whose value is not known until it is read — see [`ImageWrite`].
    ///
    /// `pub(crate)` because the other two replacement tags (`<svg>`, `<video>`) build this same leaf
    /// and have nothing live to add; they state the empty list rather than restate the field.
    #[prop(default = Vec::new())]
    pub(crate) writes: Vec<ImageWrite>,
}

/// An image element over a still, a handle, or anything that converts to one.
pub fn image(source: impl Into<ImageData>) -> ImageElement {
    let data = source.into();
    ImageElement {
        props: PrimitiveProps {
            aspect_ratio: data.still().and_then(ImageSource::aspect_ratio),
            ..PrimitiveProps::default()
        },
        source: Some(data),
        fit: ImageFit::Cover,
        tint: Color::WHITE,
        writes: Vec::new(),
    }
}

impl ImageElement {
    /// How the picture meets its box, literal or live.
    ///
    /// A value lands in the field; a signal, a producer or a provider read is kept and re-read on the
    /// paint drain, so a `<img>` whose fit follows the container re-fits without a rebuild.
    pub fn fit(mut self, fit: impl IntoProp<ImageFit>) -> Self {
        match fit.into_prop() {
            Prop::Static(fit) => self.fit = fit,
            live => {
                let write: Rc<dyn Fn(&mut ImageConfig)> =
                    Rc::new(move |config| config.fit = live.evaluate());
                self.writes.push(ImageWrite { apply: write });
            }
        }
        self
    }
    /// Modulates the image by a colour, so a monochrome icon takes the theme's ink.
    ///
    /// A multiply tint suits a white-on-transparent icon, which is what an icon font or a
    /// single-colour SVG produces. Anything else — a photo, a coloured mark — is modulated too, and
    /// the result is what the arithmetic says rather than what the caller hoped for.
    pub fn tint(mut self, tint: impl IntoProp<Color>) -> Self {
        match tint.into_prop() {
            Prop::Static(tint) => self.tint = tint,
            live => {
                let write: Rc<dyn Fn(&mut ImageConfig)> =
                    Rc::new(move |config| config.tint = live.evaluate());
                self.writes.push(ImageWrite { apply: write });
            }
        }
        self
    }
    /// Sets what this box draws: a still, or a handle whose pixels are replaced in place.
    ///
    /// A literal, a value or a signal of a still — `<img src={icon_for(state)} />` follows the same
    /// channel every other prop does. The read happens here, at build, because a source is identity
    /// and not paint: a new picture is a new texture, so the leaf is rebuilt rather than drained. The
    /// live *without* a rebuild case is the other arm: a `SceneImage` whose pixels are written in
    /// place, which an author passes as a value and not as a signal of one.
    ///
    /// The aspect ratio is stated from what is known here, so a live still keeps the ratio of the
    /// picture the leaf was built with until the rebuild lands — the same one-frame contract a
    /// viewport's snap states.
    pub fn src(mut self, source: impl IntoProp<ImageData>) -> Self {
        let data = source.into_prop().evaluate();
        self.props.aspect_ratio = data.still().and_then(ImageSource::aspect_ratio);
        self.source = Some(data);
        self
    }
    /// Binds a `ref={...}` handle to this image leaf: its rect, and its typed event channel.
    pub fn bind_ref(mut self, handle: impl Into<riode_core::dsl::RefTarget>) -> Self {
        self.props.set_ref(handle);
        self
    }

    pub fn into_leaf(mut self) -> riode_core::dsl::primitive_def::PrimitiveDef {
        if let Some(item) = &self.source {
            let (pw, ph) = item.size();
            // A handle has no size before its first frame, so pinning one here would freeze the box
            // at zero and the first frame would arrive with nowhere to land. Only a known size is
            // stated; an unwritten handle is sized by its author or by the flow around it.
            let known = pw > 0 && ph > 0;
            if known && self.props.width.is_none() && self.props.height.is_none() {
                // Bitmap pixels are *device* px: on a 2× display a 3000 px photo is
                // 1500 logical px, and stating 3000 asked the layout for ten screens.
                let scale = riode_core::foundation::scale_factor().max(1.0e-3);
                let (w, h) = (pw as f32 / scale, ph as f32 / scale);
                self.props.width =
                    Some(riode_core::foundation::Sizing::of(riode_core::foundation::Size::fixed(w)));
                self.props.height =
                    Some(riode_core::foundation::Sizing::of(riode_core::foundation::Size::fixed(h)));
            }
        }
        let config = ImageConfig {
            image: self.source.clone().unwrap_or_default(),
            fit: self.fit,
            tint: self.tint,
        };
        let mut def = riode_core::dsl::primitive_def::PrimitiveDef::new(PrimitiveAdapter::new(
            crate::config::ImageShape,
            config.clone(),
        ));
        def.props = self.props;
        // A live fit or tint is one paint binding over the whole config: every write is restated
        // from the base each drain, so the value tracks its producer and a drain that changed nothing
        // reports no dirt. The source is deliberately not one of these — a new picture is a new
        // texture, which is a rebuild, not a paint refresh.
        if !self.writes.is_empty() {
            let writes = self.writes.clone();
            let base = config;
            let binding: PrimitivePaint = Rc::new(move |primitive: &mut dyn std::any::Any| {
                let Some(config) = primitive.downcast_mut::<ImageConfig>() else {
                    return PrimitiveDirt::None;
                };
                let before = config.clone();
                *config = base.clone();
                for write in &writes {
                    (write.apply)(config);
                }
                if config.fit != before.fit || config.tint != before.tint {
                    PrimitiveDirt::Paint
                } else {
                    PrimitiveDirt::None
                }
            });
            def.bindings = DynamicBindings {
                primitive_paint: Some(binding),
                ..def.bindings.clone()
            };
            def.paint_dynamic = true;
        }
        def
    }
}
