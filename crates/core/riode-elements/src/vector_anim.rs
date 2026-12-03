// Responsibility: The `<vec>` animation wiring: reveal, morph, and motion-path pose.

use std::sync::Arc;

use riode_core::foundation::path::{length, morph, sample, PathData};
use riode_core::reactive::prop::IntoPropValue;

use crate::vector::VectorElement;

impl VectorElement {
    /// The DrawSVG reveal: the stroke paints from its start to `progress` of
    /// the path's total length.
    ///
    /// The reveal is a dash whose on-span grows: dash `[len * p, len]` walks
    /// the same geometry the dashed tessellator cuts, so progress 1 is the
    /// solid stroke and every frame between is an honest partial outline.
    /// Requires the stroke and the path to be set first — without either
    /// there is nothing to reveal, and this is a no-op. The progress value is
    /// evaluated at build time in the view's tracked scope, so a signal or a
    /// `use_animated` follower re-runs the view as it moves.
    pub fn reveal(mut self, progress: impl IntoPropValue<f32>) -> Self {
        // No path or no stroke: nothing to reveal along. A no-op, not an
        // error — the setter chain is authored and both omissions are the
        // author's own earlier line, visible in the same expression.
        let Some(path) = self.path.clone() else {
            return self;
        };
        let Some(stroke) = self.stroke.as_mut() else {
            return self;
        };
        let progress = progress.into_prop_value().evaluate().clamp(0.0, 1.0);
        let length = length(&path, 0.5);
        stroke.dash_from(&[length * progress, length]);
        self
    }

    /// MorphSVG: this element's path interpolates `from` → `to` at `t`.
    ///
    /// Same-shape pairs morph segment by segment (curves as curves); a
    /// mismatch holds the nearer endpoint. Evaluated at build time, like
    /// [`Self::reveal`].
    pub fn morph(self, from: PathData, to: PathData, t: impl IntoPropValue<f32>) -> Self {
        let t = t.into_prop_value().evaluate();
        self.path(morph(&from, &to, t))
    }

    /// MotionPath: positions the element at `t` along `track`.
    ///
    /// `sample` walks the track by arc length, so the motion is even through
    /// tight curves; the element's own `x`/`y` are overridden by the sampled
    /// point. Evaluated at build time, like the other two.
    pub fn motion(mut self, track: &Arc<PathData>, t: impl IntoPropValue<f32>) -> Self {
        let t = t.into_prop_value().evaluate();
        let at = sample(track, 0.5, t);
        self.props.x = Some(at.x);
        self.props.y = Some(at.y);
        self
    }
}