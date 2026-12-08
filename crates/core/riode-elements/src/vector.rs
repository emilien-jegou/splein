// Responsibility: The `<vec>` leaf — a runtime vector path painted as a fill
// and an optional stroke.
//
// SVGs ship as build-time rasterized pixels (`<svg>`/`include_svg!`); this is
// the runtime half — a parsed `foundation::path::PathData` stamped into the
// scene as one `DrawPath` command, under the node's own box. The engines
// rasterize it; one without a path stage falls back to the sink's
// ignore-with-warning default, like a glyph run on a headless sink.
//
// Fit: the path's local units land on the node's box by *stretch* — the
// element's `w`/`h` is the box, and the path's own bounds are its intrinsic
// size, so a path drawn 0..100 paints 100 px unless the box says otherwise.

use std::sync::Arc;

use riode_core::dsl::leaf::LeafProps;
use riode_core::foundation::path::{PathData, PathStroke};
use riode_core::foundation::{Color, Constraints, IntrinsicSize, Px, ResolvedRect};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::context::PaintContext;
use riode_core::tree::{LeafAdapter, LeafPaint, LeafShape, MeasureCtx, NodeState, NodeStyle};
use riode_elements_macros::LeafElement;

/// Declarative vector leaf data: one parsed path, fill, optional stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorConfig {
    pub path: Arc<PathData>,
    pub fill: Color,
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

impl LeafShape for VectorShape {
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

    fn paint(&self, config: &Self::Config, input: LeafPaint<'_, '_, '_, '_>) {
        config.paint(input.ctx, input.bounds);
    }
}

/// The `<vec>` element: a runtime vector path.
#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core)]
pub struct VectorElement {
    pub props: LeafProps,
    #[prop(default = None)]
    pub path: Option<Arc<PathData>>,
    #[prop(default = Color::TRANSPARENT)]
    pub fill: Color,
    #[prop(default = None)]
    pub stroke: Option<PathStroke>,
}

impl VectorElement {
    /// The SVG `d` grammar, parsed now. A malformed string is refused by
    /// name in debug (the same policy `Shadow::from` lacks) and degrades to
    /// an empty path in release — a typo must not kill a build, but it must
    /// be seen.
    pub fn d(self, d: &str) -> Self {
        match PathData::parse(d) {
            Ok(path) => self.path(path),
            Err(error) => {
                debug_assert!(false, "vec d= parse error: {error}");
                self
            }
        }
    }

    /// A path value, for a `d` built in code (morphing, codegen).
    pub fn path(mut self, path: PathData) -> Self {
        self.path = Some(Arc::new(path));
        self
    }

    /// The fill colour.
    pub fn fill(mut self, fill: impl Into<Color>) -> Self {
        self.fill = fill.into();
        self
    }

    /// A centred stroke, as one value.
    ///
    /// `stroke(PathStroke::new(2.0, Color::BLACK))` in code, `stroke="2 #ff0000"` in a view — the
    /// attribute language hands a setter one value, so the pair that used to be two arguments was a
    /// stroke no view could write. `(width, colour)` still works in code, and so does `PathStroke`.
    pub fn stroke(mut self, stroke: impl Into<PathStroke>) -> Self {
        self.stroke = Some(stroke.into());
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

    pub fn into_leaf(mut self) -> riode_core::dsl::leaf_def::LeafDef {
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
        let mut def = riode_core::dsl::leaf_def::LeafDef::new(LeafAdapter::new(
            VectorShape,
            config,
        ));
        def.props = self.props;
        def
    }

    fn config(&self) -> VectorConfig {
        VectorConfig {
            path: self
                .path
                .clone()
                .unwrap_or_else(|| Arc::new(PathData::default())),
            fill: self.fill,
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
mod vector_tests {
    use super::*;
    use riode_core::foundation::{Constraints, Point};
    use riode_core::scene::SceneChunk;
    use riode_core::tree::NodeState;
    use riode_elements_macros::view;

    #[test]
    fn a_leaf_measures_its_path_bounds() {
        let config = VectorConfig {
            path: Arc::new(PathData::parse("M 0 0 L 100 0 L 100 50 Z").expect("parses")),
            fill: Color::RED,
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
            fill: Color::RED,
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
            fill: Color::RED,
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
                assert_eq!(*fill, Color::RED);
                assert_eq!(stroke.map(|s| s.width), Some(2.0));
            }
            other => panic!("expected DrawPath, got {other:?}"),
        }
    }

    #[test]
    fn the_vec_tag_lowers_through_the_view_macro() {
        use riode_core::dsl::{ElementNode as _, IntoElement as _, LeafBuilder as _};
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
        let def = vec::build()
            .d("M 0 0 L 100 0 L 100 50 Z")
            .fill(0xFF3366)
            .into_leaf();
        assert!(def.props.width.is_some(), "bounds sized the leaf");
    }
}
