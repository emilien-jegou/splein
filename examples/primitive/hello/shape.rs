// Responsibility: Measures and paints the hello primitive's text config.

use riode::foundation::{Color, Constraints, IntrinsicSize, Point, ResolvedRect};
use riode::scene::context::PaintContext;
use riode::text::config::TextConfig;
use riode::text::context::TextContext;
use riode::tree::binding::NodeBindings;
use riode::tree::{LeafShape, MeasureCtx, NodeState, NodeStyle};

pub(super) struct HelloShape {
    pub shaping: TextContext,
}

impl LeafShape for HelloShape {
    type Config = TextConfig;

    fn measure(
        &self,
        config: &Self::Config,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        self.shaping
            .shape_config(config, ctx.constraints, ctx.resize_window)
            .total_size
    }

    fn paint(
        &self,
        config: &Self::Config,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &mut PaintContext,
        bounds: ResolvedRect,
    ) {
        let constraints = Constraints {
            min_width: 0.0,
            max_width: bounds.width,
            min_height: 0.0,
            max_height: bounds.height,
        };
        let layout = self
            .shaping
            .shape_config(config, constraints, ctx.resize_window());
        ctx.mark_has_glyph_runs();
        ctx.draw_glyphs(
            Point::new(bounds.x, bounds.y),
            layout.run.clone(),
            config.color,
        );
    }

    fn update_bindings(&self, config: &mut Self::Config, bindings: &NodeBindings) -> bool {
        bindings.update_content(&mut config.content)
    }
}

pub(super) fn default_config(content: String) -> TextConfig {
    TextConfig {
        content,
        size: 24.0,
        color: Color::WHITE,
        ..TextConfig::default()
    }
}
