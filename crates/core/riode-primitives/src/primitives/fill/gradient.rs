// Responsibility: Gradient fill — a stop list the shader walks, linear or radial.

use super::gradient_wgsl::{GRADIENT_WGSL, RADIAL_GRADIENT_WGSL};
use super::imports::write_lanes;
use riode::foundation::{Chain, Color, Geo, Pass};
use riode::reactive::prop::{IntoProp, Prop};

/// How many stops one gradient can carry.
///
/// Eight is the number a UI needs (a two-tone card, a four-stop chart, a token set's ramp) and the
/// number the uniform layout can hold without a second read. A ninth stop is refused rather than
/// dropped: a gradient that silently loses a stop is the defect this stage exists to remove.
pub const MAX_STOPS: usize = 8;

/// Uniform lanes: `params` + 8 stops + 2 alpha packs.
const LANES: usize = 1 + MAX_STOPS + 2;

/// The geometry a gradient walks its stop list along. Both kinds share the
/// same uniform layout and stop table — only the pixel-to-`t` mapping differs,
/// so the WGSL is one stage per kind, picked at [`Gradient::wgsl`].
#[derive(Clone, Debug, PartialEq)]
pub enum GradientKind {
    /// CSS `linear-gradient`: an angle in degrees, `0.0` bottom-to-top.
    Linear { angle_deg: f32 },
    /// CSS `radial-gradient`: a circle from a center (fractions of the box)
    /// with a radius in pixels; beyond the radius the last stop holds.
    Radial { center: (f32, f32), radius: f32 },
}

/// A gradient over a box: a kind and up to [`MAX_STOPS`] stops.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// The axis (linear) or circle (radial) the stops run along.
    pub kind: GradientKind,
    /// `(t, color)` pairs, ascending in `t`.
    pub stops: Vec<(f32, Color)>,
}

impl Gradient {
    /// CSS `linear-gradient(<angle>, …)`. Stops are sorted by position, so a stop list may be
    /// written in any order, and a repeated position is kept — that is how CSS draws a hard edge.
    pub fn linear<I, C>(angle_deg: f32, stops: I) -> Self
    where
        I: IntoIterator<Item = (f32, C)>,
        C: Into<Color>,
    {
        Self {
            kind: GradientKind::Linear { angle_deg },
            stops: sort_stops(stops),
        }
    }

    /// CSS `radial-gradient(circle <radius> at <x> <y>, …)`. The center is a
    /// fraction of the box (`0.5, 0.5` is the middle), the radius is in pixels
    /// and must be positive — a non-positive radius is refused rather than
    /// clamped, because it would paint a degenerate disc.
    pub fn radial<I, C>(radius: f32, center: (f32, f32), stops: I) -> Self
    where
        I: IntoIterator<Item = (f32, C)>,
        C: Into<Color>,
    {
        assert!(
            radius.is_finite() && radius > 0.0,
            "a radial gradient takes a positive radius in pixels, got {radius}"
        );
        Self {
            kind: GradientKind::Radial { center, radius },
            stops: sort_stops(stops),
        }
    }

    /// The unit direction of the gradient line in box space, where `y` grows
    /// downwards. Only the linear kind has one; a radial gradient returns the
    /// zero vector, whose lane the radial stage never reads.
    #[cfg(test)]
    fn direction(&self) -> (f32, f32) {
        match self.kind {
            GradientKind::Linear { angle_deg } => direction_of(angle_deg),
            GradientKind::Radial { .. } => (0.0, 0.0),
        }
    }
}

/// The unit direction of a CSS angle in box space, where `y` grows downwards.
fn direction_of(angle_deg: f32) -> (f32, f32) {
    let radians = angle_deg.to_radians();
    (radians.sin(), -radians.cos())
}

/// Sorts a stop list by position and refuses an empty or oversized one —
/// shared by both constructors, so the refusal reads the same for each kind.
fn sort_stops<I, C>(stops: I) -> Vec<(f32, Color)>
where
    I: IntoIterator<Item = (f32, C)>,
    C: Into<Color>,
{
    let mut stops: Vec<(f32, Color)> = stops
        .into_iter()
        .map(|(at, color)| (at, color.into()))
        .collect();
    assert!(
        !stops.is_empty() && stops.len() <= MAX_STOPS,
        "a gradient carries 1 to {MAX_STOPS} stops, this one has {}",
        stops.len()
    );
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

impl Pass for Gradient {
    fn stage(&self) -> riode::foundation::pass::StageId {
        use riode::foundation::pass::StageId;
        match self.kind {
            GradientKind::Linear { .. } => StageId::of("gradient"),
            GradientKind::Radial { .. } => StageId::of("radial-gradient"),
        }
    }

    fn uniform_size(&self) -> usize {
        LANES * 16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        let params = match self.kind {
            GradientKind::Linear { angle_deg } => {
                let (dir_x, dir_y) = direction_of(angle_deg);
                [self.stops.len() as f32, dir_x, dir_y, 0.0]
            }
            GradientKind::Radial { center, radius } => {
                [self.stops.len() as f32, center.0, center.1, radius]
            }
        };
        write_lanes(buffer, 0, &params);
        let mut alphas = [0.0f32; MAX_STOPS];
        for (index, (at, color)) in self.stops.iter().enumerate() {
            // Linear-light contract, as every other stage: the sRGB author colour converts once,
            // here, and the sRGB-tagged target re-encodes on store.
            let lin = color.to_linear();
            write_lanes(buffer, 4 * (1 + index), &[*at, lin.r, lin.g, lin.b]);
            alphas[index] = lin.a;
        }
        for (pack, chunk) in alphas.chunks(4).enumerate() {
            write_lanes(buffer, 4 * (1 + MAX_STOPS + pack), chunk);
        }
    }
}

impl IntoProp<Chain> for Gradient {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shadow_uniforms(gradient: &Gradient) -> Vec<f32> {
        let mut buffer = vec![0u8; gradient.uniform_size()];
        gradient.write_uniforms(&Geo::default(), &mut buffer);
        buffer
            .chunks_exact(4)
            .map(|lane| f32::from_le_bytes([lane[0], lane[1], lane[2], lane[3]]))
            .collect()
    }

    /// The defect this stage replaces: one stop was painted and the rest were dropped.
    #[test]
    fn every_stop_reaches_the_uniform() {
        let gradient = Gradient::linear(
            90.0,
            [(0.0, Color::hex(0x101014)), (1.0, Color::hex(0x1C1C22))],
        );
        let lanes = shadow_uniforms(&gradient);
        assert_eq!(lanes[0], 2.0, "both stops are declared to the shader");
        assert_eq!(lanes[4], 0.0, "first stop at t = 0");
        assert_eq!(lanes[8], 1.0, "second stop at t = 1");
        assert!(
            lanes[5] != lanes[9],
            "the two stops must differ, or the ramp is a flat colour"
        );
    }

    #[test]
    fn the_angle_is_css_s_own() {
        let right = Gradient::linear(90.0, [(0.0, Color::BLACK)]);
        let (x, y) = right.direction();
        assert!((x - 1.0).abs() < 1e-5 && y.abs() < 1e-5, "90deg is right: {x}, {y}");
        let down = Gradient::linear(180.0, [(0.0, Color::BLACK)]);
        let (x, y) = down.direction();
        assert!((y - 1.0).abs() < 1e-5 && x.abs() < 1e-5, "180deg is down: {x}, {y}");
    }

    #[test]
    fn stops_are_sorted_so_a_hard_edge_reads() {
        let gradient = Gradient::linear(
            0.0,
            [(1.0, Color::BLACK), (0.5, Color::WHITE), (0.5, Color::hex(0x123456))],
        );
        let positions: Vec<f32> = gradient.stops.iter().map(|(at, _)| *at).collect();
        assert_eq!(positions, vec![0.5, 0.5, 1.0]);
    }

    #[test]
    #[should_panic(expected = "a gradient carries 1 to 8 stops")]
    fn a_ninth_stop_is_refused_rather_than_dropped() {
        let stop = (0.0, Color::BLACK);
        Gradient::linear(0.0, std::iter::repeat_n(stop, MAX_STOPS + 1));
    }

    /// The radial kind packs its geometry where the linear one packs the
    /// direction: `params` is `(count, center.x, center.y, radius)`.
    #[test]
    fn a_radial_gradient_packs_center_and_radius() {
        let gradient =
            Gradient::radial(64.0, (0.5, 0.25), [(0.0, Color::BLACK), (1.0, Color::WHITE)]);
        let lanes = shadow_uniforms(&gradient);
        assert_eq!(lanes[0], 2.0, "the stop count is declared");
        assert_eq!(lanes[1], 0.5, "center.x as a fraction of the box");
        assert_eq!(lanes[2], 0.25, "center.y as a fraction of the box");
        assert_eq!(lanes[3], 64.0, "the radius, in pixels");
    }

    #[test]
    fn a_radial_gradient_selects_the_radial_stage() {
        let radial = Gradient::radial(64.0, (0.5, 0.5), [(0.0, Color::BLACK)]);
        let linear = Gradient::linear(0.0, [(0.0, Color::BLACK)]);
        assert_ne!(
            radial.stage(),
            linear.stage(),
            "each kind walks its own stage"
        );
        assert_eq!(radial.uniform_size(), linear.uniform_size(), "same lane layout");
    }

    #[test]
    #[should_panic(expected = "a radial gradient takes a positive radius")]
    fn a_non_positive_radius_is_refused_rather_than_clamped() {
        Gradient::radial(0.0, (0.5, 0.5), [(0.0, Color::BLACK)]);
    }
}
