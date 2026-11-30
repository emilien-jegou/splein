// Responsibility: Linear gradient fill — a stop list the shader actually walks.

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

pub const GRADIENT_WGSL: &str = r#"
// pass-uniforms: GradientUniforms
struct GradientUniforms {
    params: vec4<f32>,             // x = stop count, y = cos(angle), z = sin(angle)
    s0: vec4<f32>,                 // (t, linear r, g, b) per stop, ascending in t
    s1: vec4<f32>,
    s2: vec4<f32>,
    s3: vec4<f32>,
    s4: vec4<f32>,
    s5: vec4<f32>,
    s6: vec4<f32>,
    s7: vec4<f32>,
    a0: vec4<f32>,                 // per-stop alpha, 4 packed per lane
    a1: vec4<f32>,
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: GradientUniforms) {
    let coverage = sdf_coverage((*payload).dist);
    let count = u32(u.params.x + 0.5);

    // The gradient line, in CSS's own angle convention: 0deg is up, 90deg is right, and the box
    // is not square, so the line's length is the box projected on the direction.
    let dir = vec2<f32>(u.params.y, u.params.z);
    let box = max(vec2<f32>(geo.width, geo.height), vec2<f32>(1.0));
    let span = max(abs(dir.x) * box.x + abs(dir.y) * box.y, 1e-4);
    let offset = dot(((*payload).uv - vec2<f32>(0.5)) * box, dir) / span;
    let t = clamp(0.5 + offset, 0.0, 1.0);

    // Flat uniform lanes into arrays, so the walk is a loop rather than a select ladder.
    let stop_t = array<f32, 8>(u.s0.x, u.s1.x, u.s2.x, u.s3.x, u.s4.x, u.s5.x, u.s6.x, u.s7.x);
    let stop_rgb = array<vec3<f32>, 8>(
        u.s0.yzw, u.s1.yzw, u.s2.yzw, u.s3.yzw, u.s4.yzw, u.s5.yzw, u.s6.yzw, u.s7.yzw,
    );
    let stop_a = array<f32, 8>(u.a0.x, u.a0.y, u.a0.z, u.a0.w, u.a1.x, u.a1.y, u.a1.z, u.a1.w);

    var src = vec4<f32>(stop_rgb[0], stop_a[0]);
    for (var i: u32 = 1u; i < count; i = i + 1u) {
        let t0 = stop_t[i - 1u];
        if (t >= t0) {
            let span_t = max(stop_t[i] - t0, 1e-5);
            let k = clamp((t - t0) / span_t, 0.0, 1.0);
            src = vec4<f32>(mix(stop_rgb[i - 1u], stop_rgb[i], k), mix(stop_a[i - 1u], stop_a[i], k));
        }
    }

    // Premultiplied alpha blend over the current payload colour, exactly as `Fill` does.
    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

/// A linear gradient over a box: an angle in CSS degrees and up to [`MAX_STOPS`] stops.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// CSS angle: `0.0` paints bottom-to-top, `90.0` left-to-right.
    pub angle_deg: f32,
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
        Self { angle_deg, stops }
    }

    /// The unit direction of the gradient line in box space, where `y` grows downwards.
    fn direction(&self) -> (f32, f32) {
        let radians = self.angle_deg.to_radians();
        (radians.sin(), -radians.cos())
    }
}

impl Pass for Gradient {
    fn wgsl(&self) -> &'static str {
        GRADIENT_WGSL
    }

    fn uniform_size(&self) -> usize {
        LANES * 16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        let (dir_x, dir_y) = self.direction();
        write_lanes(buffer, 0, &[self.stops.len() as f32, dir_x, dir_y, 0.0]);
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
}
