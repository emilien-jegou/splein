// Responsibility: First-class declarative builder for raster images with object-fit scaling.

pub mod loader;
pub mod raster;
pub mod task;

pub use loader::load_asset;
pub use raster::ImageProcessor;
pub use task::{ImageTask, IMAGE_KIND};

use crate::config::ImageConfig;
use riode_core::dsl::core_props::{CoreProps, HasCoreProps};
use riode_core::dsl::element::Element;
use riode_core::dsl::leaf::{LeafBuilder, LeafProps};
use riode_core::dsl::IntoElement;
use riode_core::foundation::ImageFit;
use riode_core::scene::image::ImageSource;

#[derive(Clone)]
pub struct ImageElement {
    pub props: LeafProps,
    pub source: Option<ImageSource>,
    pub fit: ImageFit,
}

impl HasCoreProps for ImageElement {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.props.core
    }
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.props.core
    }
}

impl LeafBuilder for ImageElement {
    fn leaf(&mut self) -> &mut LeafProps {
        &mut self.props
    }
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

pub fn build() -> ImageElement {
    ImageElement {
        props: LeafProps::default(),
        source: None,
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
                self.props.width = Some(riode_core::foundation::Size::fixed(w));
                self.props.height = Some(riode_core::foundation::Size::fixed(h));
            }
        }
        let config = ImageConfig {
            image: self.source.clone().unwrap_or_else(ImageSource::empty),
            fit: self.fit,
        };
        let mut def = riode_core::dsl::leaf_def::LeafDef::new(config);
        def.props = self.props;
        def
    }
}

impl IntoElement for ImageElement {
    fn into_element(self) -> Element {
        Element::new(self.into_leaf())
    }
}
