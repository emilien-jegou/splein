// Responsibility: Measures and paints the hello primitive's text config.

use riode::foundation::{Color, Constraints, IntrinsicSize, Point};
use riode::text::config::TextConfig;
use riode::text::context::TextContext;
use riode::tree::binding::NodeBindings;
use riode::tree::{MeasureCtx, NodeState, NodeStyle, PaintCall, PrimitiveShape};

pub(super) struct HelloShape {
    pub shaping: TextContext,
}

impl PrimitiveShape for HelloShape {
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

    fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>) {
        let bounds = input.bounds;
        let constraints = Constraints {
            min_width: 0.0,
            max_width: bounds.width,
            min_height: 0.0,
            max_height: bounds.height,
        };
        let layout = self
            .shaping
            .shape_config(config, constraints, input.ctx.resize_window());
        input.ctx.mark_has_glyph_runs();
        input
            .ctx
            .draw_glyphs()
            .origin(Point::new(bounds.x, bounds.y))
            .run(layout.run.clone())
            .color(config.color)
            .call();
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
