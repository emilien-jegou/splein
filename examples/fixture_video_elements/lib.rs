// Responsibility: A third-party leaf element — the `videoframe` tag — defined with
// zero support from `riode` or `riode-macros`. This is the entire extension
// contract:
//
//   1. implement `Primitive` (`measure`, `paint`, `as_any`; everything else
//      defaults to a no-op mapped to an engine phase),
//   2. expose a `build()` entry point under a module named after the tag,
//   3. `use` it — `view!` resolves `<videoframe>` by plain name lookup at the
//      call site, exactly like the built-in `text` / `img` / `svg`.
//
// The tag is not called `video`: `riode` ships that name now (a clip in a box,
// `riode::video`), and a built-in tag shadows an app's own module of the same
// name silently. What this fixture proves is the open leaf path, which the name
// is incidental to.
//
// The fixture plays one still frame; a real element would decode video. What
// is under test is the open leaf path, not the codec.

pub mod videoframe {
    use riode::dsl::core_props::{CoreElement, CoreProps, HasCoreProps};
    use riode::dsl::{Element, IntoElement, PrimitiveBuilder, PrimitiveDef, PrimitiveProps};
    use riode::foundation::{IntrinsicSize, Px, ResolvedRect};
    use riode::prelude::Primitive;
    use riode::scene::image::ImageSource;
    use riode::scene::PaintContext;
    use riode::tree::kind::{LeafChange, MeasureCtx};
    use riode::tree::{DirtyFlags, NodeState, NodeStyle};

    /// The retained video leaf: paints its frame letterboxed (CSS `contain`).
    pub struct VideoFrame {
        frame: ImageSource,
    }

    impl Primitive for VideoFrame {
        fn measure(
            &self,
            _style: &NodeStyle,
            _state: &mut NodeState,
            ctx: &MeasureCtx,
        ) -> IntrinsicSize {
            let (iw, ih) = (
                Px::from(self.frame.width as f32),
                Px::from(self.frame.height as f32),
            );
            if iw.is_zero() || ih.is_zero() {
                return IntrinsicSize::default();
            }
            let ratio = iw.get() / ih.get();
            // `contain`: the frame fits inside the offer, and `at_most` is where "no ceiling at
            // all" and "a ceiling" read the same, so neither axis needs an `is_finite` branch.
            let mut w = iw.at_most(ctx.constraints.max_width);
            let mut h = Px::from(w.get() / ratio);
            let capped = h.at_most(ctx.constraints.max_height);
            if capped < h {
                h = capped;
                w = Px::from(h.get() * ratio);
            }
            IntrinsicSize::of(w, h)
        }

        fn paint(
            &self,
            _style: &NodeStyle,
            _state: &mut NodeState,
            ctx: &mut PaintContext,
            bounds: ResolvedRect,
        ) {
            let (iw, ih) = (self.frame.width as f32, self.frame.height as f32);
            if iw <= 0.0 || ih <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
                return;
            }
            let scale = (bounds.width / iw).min(bounds.height / ih);
            let (w, h) = (iw * scale, ih * scale);
            let x = bounds.x + (bounds.width - w) * 0.5;
            let y = bounds.y + (bounds.height - h) * 0.5;
            ctx.draw_image()
                .rect(ResolvedRect::builder().x(x).y(y).width(w).height(h).build())
                .image(self.frame.clone())
                .tint(riode::foundation::Color::WHITE)
                .call();
        }

        fn reconcile(&self, next: &dyn Primitive) -> Option<LeafChange> {
            next.as_any().downcast_ref::<VideoFrame>()?;
            Some(LeafChange {
                dirty: DirtyFlags::MEASURE | DirtyFlags::LAYOUT,
                ..LeafChange::default()
            })
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// The declarative builder for `<videoframe>`: the same [`PrimitiveProps`] block every
    /// leaf carries, plus the frame source.
    #[derive(Clone)]
    pub struct VideoElement {
        props: PrimitiveProps,
        frame: Option<ImageSource>,
    }

    impl PrimitiveBuilder for VideoElement {
        fn leaf(&mut self) -> &mut PrimitiveProps {
            &mut self.props
        }
    }

    impl HasCoreProps for VideoElement {
        fn core_props(&self) -> &CoreProps {
            &self.props.core
        }
    }

    impl CoreElement for VideoElement {
        fn core_props_mut(&mut self) -> &mut CoreProps {
            &mut self.props.core
        }
    }

    impl VideoElement {
        /// Sets the pixels to play. The source of `<videoframe src=…>`.
        pub fn src(mut self, frame: ImageSource) -> Self {
            self.frame = Some(frame);
            self
        }

        /// Lowers the builder into the erased leaf shape every element shares —
        /// the same path the built-ins take. No engine involvement.
        pub fn into_leaf(self) -> PrimitiveDef {
            let mut def = PrimitiveDef::new(VideoFrame {
                frame: self.frame.unwrap_or_else(ImageSource::empty),
            });
            def.props = self.props;
            def
        }
    }

    impl IntoElement for VideoElement {
        fn into_element(self) -> Element {
            Element::new(self.into_leaf())
        }
    }

    /// The tag namespace: `<videoframe>` lowers to `videoframe::build()` and fills itself
    /// through setters (`.src(...)`, plus every [`PrimitiveBuilder`] property).
    pub fn build() -> VideoElement {
        VideoElement {
            props: PrimitiveProps::default(),
            frame: None,
        }
    }
}
