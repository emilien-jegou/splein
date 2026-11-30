// Responsibility: First-class declarative builder for raster images with object-fit scaling.

pub mod loader;
pub mod raster;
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
macro_rules! __riode_img_margin_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            box_spacing { "margin", ::riode::foundation::Margin, ; $value }
        }
    };
}

pub use loader::load_asset;
pub use raster::ImageProcessor;
pub use riode_elements_tasks::{ImageTask, IMAGE_KIND};

use crate::config::ImageConfig;
use riode_core::dsl::leaf::LeafProps;
use riode_core::foundation::ImageFit;
use riode_core::scene::image::ImageSource;
use riode_core::tree::LeafAdapter;
use riode_elements_macros::LeafElement;

#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core)]
pub struct ImageElement {
    pub props: LeafProps,
    #[prop(default = None)]
    pub source: Option<ImageSource>,
    #[prop(default = ImageFit::Cover)]
    pub fit: ImageFit,
}

pub fn image(source: ImageSource) -> ImageElement {
    ImageElement {
        props: LeafProps {
            aspect_ratio: source.aspect_ratio(),
            ..LeafProps::default()
        },
        source: Some(source),
        fit: ImageFit::Cover,
    }
}

impl ImageElement {
    pub fn fit(mut self, fit: impl Into<ImageFit>) -> Self {
        self.fit = fit.into();
        self
    }
    pub fn src(mut self, source: ImageSource) -> Self {
        self.props.aspect_ratio = source.aspect_ratio();
        self.source = Some(source);
        self
    }

    pub fn into_leaf(mut self) -> riode_core::dsl::leaf_def::LeafDef {
        if let Some(source) = &self.source {
            if self.props.width.is_none() && self.props.height.is_none() {
                let (w, h) = (source.width as f32, source.height as f32);
                self.props.width =
                    Some(riode_core::foundation::Sizing::of(riode_core::foundation::Size::fixed(w)));
                self.props.height =
                    Some(riode_core::foundation::Sizing::of(riode_core::foundation::Size::fixed(h)));
            }
        }
        let config = ImageConfig {
            image: self.source.clone().unwrap_or_else(ImageSource::empty),
            fit: self.fit,
        };
        let mut def = riode_core::dsl::leaf_def::LeafDef::new(LeafAdapter::new(
            crate::config::ImageShape,
            config,
        ));
        def.props = self.props;
        def
    }
}
