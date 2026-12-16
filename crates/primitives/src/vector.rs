// Responsibility: The `<vec>` leaf — a runtime vector path painted as a fill
// and an optional stroke.
//
// The one-shot half of the vector story: a parsed `foundation::path::PathData` stamped into the scene
// as one `DrawPath` command, under the node's own box. The engines rasterize it; one without a path
// stage falls back to the sink's ignore-with-warning default, like a glyph run on a headless sink.
// (`<svg>` draws a whole document, `svg.rs`; both fill the same command.)
//
// Fit: the path's local units land on the node's box by *stretch* — the
// element's `w`/`h` is the box, and the path's own bounds are its intrinsic
// size, so a path drawn 0..100 paints 100 px unless the box says otherwise.

use std::rc::Rc;
use std::sync::Arc;

use riode_core::dsl::primitive::PrimitiveProps;
use riode_core::foundation::path::{PathData, PathStroke};
use riode_core::foundation::{Color, Constraints, IntrinsicSize, Px, ResolvedRect};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::context::PaintContext;
use riode_core::tree::binding::{DynamicBindings, PrimitivePaint};
use riode_core::tree::{
    PrimitiveAdapter, PrimitiveDirt, PaintCall, PrimitiveShape, MeasureCtx, NodeBindings, NodeState, NodeStyle,
};
use riode_primitives_macros::LeafElement;

/// Declarative vector leaf data: one parsed path, fill, optional stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorConfig {
    pub path: Arc<PathData>,
    /// The fill, or `None` for an outline — the command's own absence, carried rather than faked.
    pub fill: Option<Color>,
    pub stroke: Option<PathStroke>,
}

impl VectorConfig {
    /// The path's own bounds — the intrinsic size a box-less `vec` asks for.
    fn measure(&self, _constraints: Constraints) -> IntrinsicSize {
        match self.path.bounds(0.5) {
            Some(b) => IntrinsicSize::of(Px::from(b.width), Px::from(b.height)),
            None => IntrinsicSize::default(),
        }
    }

    fn paint(&self, ctx: &mut PaintContext<'_>, bounds: ResolvedRect) {
        ctx.command(SceneCommand::DrawPath {
            rect: bounds,
            path: Arc::clone(&self.path),
            fill: self.fill,
            stroke: self.stroke,
        });
    }
}

/// The rendering behavior: a vector leaf measures and paints its path, and
/// carries no selection or sidecar state.
pub struct VectorShape;

impl PrimitiveShape for VectorShape {
    type Config = VectorConfig;

    fn measure(
        &self,
        config: &Self::Config,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        config.measure(ctx.constraints)
    }

    fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>) {
        config.paint(input.ctx, input.bounds);
    }

    /// The stroke says how far its ribbon paints outside the path; a fill paints inside the box and
    /// adds nothing. The bound assumes the path is drawn at its own size, which is what a `<vec>`
    /// sizes itself to when no box is given — a stretched-up box scales the ribbon with it.
    fn ink_reach(&self, config: &Self::Config, _style: &NodeStyle, _state: &NodeState) -> f32 {
        config.stroke.as_ref().map_or(0.0, PathStroke::ink_reach)
    }

    /// The paint drain: a live colour or stroke is restated into the config, and the dirt it reports
    /// is what makes the frame re-stamp the path.
    ///
    /// The binding is the leaf's own (`VectorElement::into_leaf` installs one only when a write is
    /// live), so a static `vec` pays nothing here — `update_primitive_paint` returns `None` for a
    /// store with no binding.
    fn update_paint_bindings(&self, config: &mut Self::Config, bindings: &NodeBindings) -> PrimitiveDirt {
        bindings.update_primitive_paint(config)
    }
}

/// One live write onto the vector's config: a colour or a stroke that came from a signal, a
/// producer or a provider read rather than from a value.
///
/// A static value lands in the field it belongs to and costs nothing; a live one is kept here and
/// [`VectorElement::into_leaf`] installs the single binding that restates the config each drain.
#[derive(Clone)]
struct VectorWrite {
    apply: Rc<dyn Fn(&mut VectorConfig)>,
}

/// The command's fill, from the colour the element states.
///
/// A fully transparent fill is the absence it looks like: the picture is identical either way, and
/// stating `Some` would tessellate a surface nothing can see — which is most of this element's uses,
/// since an icon is a stroke. One rule, read by the build and by the live write.
fn as_fill(fill: Color) -> Option<Color> {
    (fill.a > 0.0).then_some(fill)
}

/// The `<vec>` element: a runtime vector path.
#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core, tag)]
pub struct VectorElement {
    pub props: PrimitiveProps,
    #[prop(default = None)]
    pub path: Option<Arc<PathData>>,
    #[prop(default = Color::TRANSPARENT)]
    pub fill: Color,
    #[prop(default = None)]
    pub stroke: Option<PathStroke>,
    /// The writes whose value is not known until it is read — see [`VectorWrite`].
    #[prop(default = Vec::new())]
    writes: Vec<VectorWrite>,
}

impl VectorElement {
    /// The SVG `d` grammar, or a path that follows a signal.
    ///
    /// The string spelling parses in the door (`IntoProp<PathData> for &'static str`), so one setter
    /// takes a literal, a `PathData`, a signal of either and a closure returning one. A malformed
    /// string is refused by name in debug and degrades to an empty path in release — a typo must not
    /// kill a build, but it must be seen.
    ///
    /// A *live* path is evaluated here, at build, and not on a paint drain: new geometry is a
    /// re-stamp of the vertex data, not a colour refresh. That is the same rule
    /// [`morph`](Self::morph) and [`reveal`](Self::reveal) follow — the read is tracked, so the view
    /// re-runs and the leaf is rebuilt — and it is why a path needs no `writes` entry.
    pub fn d(mut self, d: impl IntoProp<PathData>) -> Self {
        self.path = Some(Arc::new(d.into_prop().evaluate()));
        self
    }

    /// A path value, for a `d` built in code (morphing, codegen).
    pub fn path(mut self, path: PathData) -> Self {
        self.path = Some(Arc::new(path));
        self
    }

    /// The fill colour, or whatever produces it: `<vec fill={tone} />` follows the signal the way
    /// `<g fill={tone} />` does.
    ///
    /// A value lands in the field and costs nothing; a producer, a signal or a provider read is kept
    /// and re-read on the paint drain, so the path re-colours without a rebuild.
    pub fn fill(mut self, fill: impl IntoProp<Color>) -> Self {
        match fill.into_prop() {
            Prop::Static(fill) => self.fill = fill,
            live => {
                let write: Rc<dyn Fn(&mut VectorConfig)> =
                    Rc::new(move |config| config.fill = as_fill(live.evaluate()));
                self.writes.push(VectorWrite { apply: write });
            }
        }
        self
    }

    /// A centred stroke, as one value.
    ///
    /// `stroke(PathStroke::new(2.0, Color::BLACK))` in code, `stroke="2 #ff0000"` in a view — the
    /// attribute language hands a setter one value, so the pair that used to be two arguments was a
    /// stroke no view could write. `(width, colour)` still works in code, and so does `PathStroke`.
    ///
    /// It takes a `Prop` for the same reason [`fill`](Self::fill) does: a stroke that follows a
    /// signal is a value the path paints with, and re-reading it is the leaf's paint drain.
    pub fn stroke(mut self, stroke: impl IntoProp<Option<PathStroke>>) -> Self {
        match stroke.into_prop() {
            Prop::Static(stroke) => self.stroke = stroke,
            live => {
                let write: Rc<dyn Fn(&mut VectorConfig)> =
                    Rc::new(move |config| config.stroke = live.evaluate());
                self.writes.push(VectorWrite { apply: write });
            }
        }
        self
    }

    /// Sets the stroke's dash pattern: alternating on/off lengths in path
    /// units (`&[4.0, 2.0]`). No-op without a stroke — set `stroke` first.
    /// A pattern whose single on-span grows with a signal is the DrawSVG
    /// reveal: the geometry is cut by length, so the reveal animates by
    /// authoring the span from a signal.
    pub fn dash(mut self, pattern: &[f32]) -> Self {
        if let Some(stroke) = self.stroke.as_mut() {
            stroke.dash_from(pattern);
        }
        self
    }

    pub fn into_leaf(mut self) -> riode_core::dsl::primitive_def::PrimitiveDef {
        // A path's own bounds are the intrinsic size, exactly like an
        // image's pixel size — a `vec` with no box sizes to its drawing.
        if (self.props.width.is_none() || self.props.height.is_none()) && self.path.is_some() {
            let config = self.config();
            if let Some(b) = config.path.bounds(0.5) {
                if b.width.is_finite() && b.height.is_finite() {
                    let size = riode_core::foundation::Sizing::of(
                        riode_core::foundation::Size::fixed(b.width.max(0.0)),
                    );
                    let height = riode_core::foundation::Sizing::of(
                        riode_core::foundation::Size::fixed(b.height.max(0.0)),
                    );
                    if self.props.width.is_none() {
                        self.props.width = Some(size);
                    }
                    if self.props.height.is_none() {
                        self.props.height = Some(height);
                    }
                }
            }
        }
        let config = self.config();
        let mut def = riode_core::dsl::primitive_def::PrimitiveDef::new(PrimitiveAdapter::new(
            VectorShape,
            config.clone(),
        ));
        def.props = self.props;
        // A live colour or stroke is one paint binding over the whole config: every write is
        // restated from the base each drain, so the value tracks its producer and a drain that
        // changed nothing reports no dirt. A path is not one of these — morphing a `d` is a
        // geometry change (`vector_anim`), not a paint refresh.
        if !self.writes.is_empty() {
            let writes = self.writes.clone();
            let base = config;
            let binding: PrimitivePaint = Rc::new(move |primitive: &mut dyn std::any::Any| {
                let Some(config) = primitive.downcast_mut::<VectorConfig>() else {
                    return PrimitiveDirt::None;
                };
                let before = config.clone();
                *config = base.clone();
                for write in &writes {
                    (write.apply)(config);
                }
                if config.fill != before.fill || config.stroke != before.stroke {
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

    /// The config a caller's values state, before any live write is applied — the base a drain
    /// restates from.
    fn config(&self) -> VectorConfig {
        VectorConfig {
            path: self
                .path
                .clone()
                .unwrap_or_else(|| Arc::new(PathData::default())),
            fill: as_fill(self.fill),
            stroke: self.stroke,
        }
    }

    /// Binds a `ref={...}` handle to this path leaf: its rect, and its typed event channel.
    pub fn bind_ref(mut self, handle: impl Into<riode_core::dsl::RefTarget>) -> Self {
        self.props.set_ref(handle);
        self
    }
}

#[cfg(test)]
#[path = "vector_ink_tests.rs"]
mod vector_ink_tests;

#[cfg(test)]
mod vector_tests {
    use super::*;
    use riode_core::foundation::{Constraints, Point};
    use riode_core::scene::SceneChunk;
    
    use riode_primitives_macros::view;

    #[test]
    fn a_leaf_measures_its_path_bounds() {
        let config = VectorConfig {
            path: Arc::new(PathData::parse("M 0 0 L 100 0 L 100 50 Z").expect("parses")),
            fill: Some(Color::RED),
            stroke: None,
        };
        let size = config.measure(Constraints::UNCONSTRAINED);
        assert_eq!(size.width.get(), 100.0);
        assert_eq!(size.height.get(), 50.0);
    }

    #[test]
    fn an_empty_leaf_measures_zero() {
        let config = VectorConfig {
            path: Arc::new(PathData::default()),
            fill: Some(Color::RED),
            stroke: None,
        };
        let size = config.measure(Constraints::UNCONSTRAINED);
        assert_eq!(size.width.get(), 0.0);
        assert_eq!(size.height.get(), 0.0);
    }

    #[test]
    fn a_painted_leaf_stamps_one_draw_path() {
        let config = VectorConfig {
            path: Arc::new(PathData::parse("M 0 0 L 10 10").expect("parses")),
            fill: Some(Color::RED),
            stroke: Some(PathStroke::new(2.0, Color::BLACK)),
        };
        let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
        let mut ctx = PaintContext::new(&mut chunk);
        config.paint(
            &mut ctx,
            ResolvedRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 },
        );
        let commands = chunk.commands.as_ref();
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            SceneCommand::DrawPath { rect, path, fill, stroke } => {
                assert_eq!(rect.width, 10.0);
                assert_eq!(path.segments.len(), 2);
                assert_eq!(*fill, Some(Color::RED));
                assert_eq!(stroke.map(|s| s.width), Some(2.0));
            }
            other => panic!("expected DrawPath, got {other:?}"),
        }
    }

    #[test]
    fn the_vec_tag_lowers_through_the_view_macro() {
        use riode_core::dsl::{ElementNode as _, IntoElement as _, PrimitiveBuilder as _};
        use crate::vector as vec;
        // The builtin-tag lowering: `vec::build()` plus attribute setters.
        let el = view! {
            <vec key="mark" d="M 0 0 L 100 0 L 100 50 Z" fill=0xFF3366 />
        }
        .into_element();
        assert_eq!(
            el.0.key().map(|k| k.to_string()),
            Some("mark".to_string()),
            "the tag lowered to our leaf"
        );
        // The builder path, where the leaf's own contract is assertable:
        // a box-less vec sizes to its path's bounds.
        let def = build()
            .d("M 0 0 L 100 0 L 100 50 Z")
            .fill(0xFF3366)
            .into_leaf();
        assert!(def.props.width.is_some(), "bounds sized the leaf");
    }
}
