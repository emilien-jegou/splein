// Responsibility: Acceptance fixture 2 — a crate's own `img` replacing the built-in.
//
// The local `img` module shadows the `riode::prelude::*` glob, so `<img>` in
// `view!` lowers to *this* crate's element, not the built-in. No fork, no
// registration: plain name resolution at the call site.

use riode::dsl::core_props::{CoreElement, CoreProps, HasCoreProps};
use riode::dsl::{Element, IntoElement, PrimitiveBuilder, PrimitiveDef, PrimitiveProps};
use riode::foundation::{IntrinsicSize, Px, ResolvedRect};
use riode::prelude::Primitive;
use riode::scene::image::ImageSource;
use riode::scene::PaintContext;
use riode::tree::kind::{LeafChange, MeasureCtx};
use riode::tree::{DirtyFlags, NodeState, NodeStyle};

/// The override's leaf: same pixels, `contain` fit — the built-in covers
/// (crops); this one letterboxes. Different behavior, same tag.
pub struct FitImage {
    image: ImageSource,
}

impl Primitive for FitImage {
    fn measure(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        let (iw, ih) = (
            Px::from(self.image.width as f32),
            Px::from(self.image.height as f32),
        );
        if iw.is_zero() || ih.is_zero() {
            return IntrinsicSize::default();
        }
        let ratio = iw.get() / ih.get();
        // A bounded, non-zero offer fits the picture to it; an unbounded or collapsed one leaves
        // the picture at its own size.
        let ceiling = iw.at_most(ctx.constraints.max_width);
        if ceiling.is_zero() {
            return IntrinsicSize::of(iw, ih);
        }
        IntrinsicSize::of(ceiling, Px::from(ceiling.get() / ratio))
    }

    fn min_content(&self, _style: &NodeStyle, _axis: riode::foundation::Direction) -> f32 {
        self.image.width as f32
    }

    fn paint(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &mut PaintContext,
        bounds: ResolvedRect,
    ) {
        let (iw, ih) = (self.image.width as f32, self.image.height as f32);
        if iw <= 0.0 || ih <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let scale = (bounds.width / iw).min(bounds.height / ih);
        let (w, h) = (iw * scale, ih * scale);
        let x = bounds.x + (bounds.width - w) * 0.5;
        let y = bounds.y + (bounds.height - h) * 0.5;
        ctx.draw_image()
            .rect(ResolvedRect::builder().x(x).y(y).width(w).height(h).build())
            .image(self.image.clone())
            .tint(riode::foundation::Color::WHITE)
            .call();
    }

    fn reconcile(&self, next: &dyn Primitive) -> Option<LeafChange> {
        next.as_any().downcast_ref::<FitImage>()?;
        Some(LeafChange {
            dirty: DirtyFlags::MEASURE | DirtyFlags::LAYOUT,
            ..LeafChange::default()
        })
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[derive(Clone)]
pub struct ImgElement {
    props: PrimitiveProps,
    image: Option<ImageSource>,
}

impl PrimitiveBuilder for ImgElement {
    fn leaf(&mut self) -> &mut PrimitiveProps {
        &mut self.props
    }
}

impl HasCoreProps for ImgElement {
    fn core_props(&self) -> &CoreProps {
        &self.props.core
    }
}

impl CoreElement for ImgElement {
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.props.core
    }
}

impl ImgElement {
    pub fn src(mut self, image: ImageSource) -> Self {
        let (w, h) = (image.width as f32, image.height as f32);
        self.props.aspect_ratio = (w > 0.0 && h > 0.0).then(|| w / h);
        self.image = Some(image);
        self
    }

    pub fn into_leaf(self) -> PrimitiveDef {
        let mut def = PrimitiveDef::new(FitImage {
            image: self.image.unwrap_or_else(ImageSource::empty),
        });
        def.props = self.props;
        def
    }
}

impl IntoElement for ImgElement {
    fn into_element(self) -> Element {
        Element::new(self.into_leaf())
    }
}

/// Shadows the built-in `img` glob: this crate's `img::build()` wins.
pub mod img {
    pub fn build() -> super::ImgElement {
        super::ImgElement {
            props: super::PrimitiveProps::default(),
            image: None,
        }
    }
}

pub mod view;

pub use view::Page;
