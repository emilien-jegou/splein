// Responsibility: The colour-matrix effect stage — CSS `filter` colour maths
// (saturate, brightness, contrast, invert, hue-rotate, grayscale) as one
// 4x5 matrix pass.
//
// The second filter-chain member, next to the backdrop blur: a matrix pass
// sits in a `composite=` chain and recolours the node's own composited
// content, which is the CSS element-filter semantics. The engine hands the
// composite payload in premultiplied alpha; the CSS matrices are defined on
// straight alpha, so the body unpremultiplies, applies the matrix, and
// re-premultiplies, holding alpha except where a row says otherwise.
//
// The matrices are the SVG/CSS filter reference values, which are fitted in
// gamma-encoded sRGB — so this pass declares [`Space::Gamma`] and the engine
// encodes on the way in and decodes on the way out. The same values drive
// the CPU `apply`, so the engine's software path and the tests share one
// implementation.

mod parse;

use super::imports::*;
use riode::foundation::{Geo, Pass, Space};

/// One 4x5 colour matrix: four rows of (r, g, b, a) coefficients plus an
/// offset per row, in row-major order. Row *i* computes output channel *i*
/// as the dot of the input channels with the row plus its offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorMatrix {
    /// 20 floats: four rows of five.
    m: [f32; 20],
}

fn rows(m: [f32; 20]) -> ColorMatrix {
    ColorMatrix { m }
}

impl ColorMatrix {
    /// Builds from 20 row-major floats (four rows of five).
    pub fn from_rows(m: [f32; 20]) -> Self {
        rows(m)
    }

    /// The matrix that applies `self` and then `outer`: the composition
    /// `outer ∘ self`. What a comma list of filter functions reads as one
    /// stage.
    pub fn compose(&self, outer: &ColorMatrix) -> ColorMatrix {
        // Affine product outer · self: row r of the product mixes the
        // *outer* row's coefficients against the *inner* matrix's columns,
        // and the offset picks up the outer row's bias against the inner
        // map plus the outer bias itself.
        let a = &self.m;
        let b = &outer.m;
        let mut m = [0.0; 20];
        for r in 0..4 {
            for c in 0..4 {
                m[r * 5 + c] = (0..4)
                    .map(|k| b[r * 5 + k] * a[k * 5 + c])
                    .sum::<f32>();
            }
            m[r * 5 + 4] = (0..4).map(|k| b[r * 5 + k] * a[k * 5 + 4]).sum::<f32>()
                + b[r * 5 + 4];
        }
        rows(m)
    }

    /// Leaves every channel as it is.
    pub fn identity() -> Self {
        rows([
            1.0, 0.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// Scales the straight-alpha colour: `1.0` is unchanged, `0.0` is black.
    pub fn brightness(b: f32) -> Self {
        rows([
            b, 0.0, 0.0, 0.0, 0.0, //
            0.0, b, 0.0, 0.0, 0.0, //
            0.0, 0.0, b, 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// Mixes each channel toward the Rec. 709 luma; `0.0` is grayscale,
    /// `1.0` unchanged. The CSS filter is `saturate`, so this is the
    /// complement: `grayscale = saturate(0)`.
    pub fn saturate(s: f32) -> Self {
        // The SVG filter-effects reference matrix for `feColorMatrix
        // type="saturate"`.
        let lr = 0.213 + 0.787 * s;
        let lg = 0.715 - 0.715 * s;
        let lb = 0.072 - 0.072 * s;
        let mr = 0.213 - 0.213 * s;
        let mg = 0.715 + 0.285 * s;
        let mb = 0.072 - 0.072 * s;
        let br = 0.213 - 0.213 * s;
        let bg = 0.715 - 0.715 * s;
        let bb = 0.072 + 0.928 * s;
        rows([
            lr, lg, lb, 0.0, 0.0, //
            mr, mg, mb, 0.0, 0.0, //
            br, bg, bb, 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// `saturate(0)`: every pixel to its luma.
    pub fn grayscale() -> Self {
        Self::saturate(0.0)
    }

    /// Interpolates each channel between its inverse (`1.0`) and itself
    /// (`0.0`); the CSS `invert` filter.
    pub fn invert(i: f32) -> Self {
        rows([
            1.0 - 2.0 * i, 0.0, 0.0, 0.0, i, //
            0.0, 1.0 - 2.0 * i, 0.0, 0.0, i, //
            0.0, 0.0, 1.0 - 2.0 * i, 0.0, i, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// CSS `contrast(c)`: steeper or flatter around mid grey.
    pub fn contrast(c: f32) -> Self {
        rows([
            c, 0.0, 0.0, 0.0, 0.5 - 0.5 * c, //
            0.0, c, 0.0, 0.0, 0.5 - 0.5 * c, //
            0.0, 0.0, c, 0.0, 0.5 - 0.5 * c, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// Rotates the hue by `degrees` around the Rec. 709 luma axis; the SVG
    /// `feColorMatrix type="hueRotate"` reference matrix.
    pub fn hue_rotate(degrees: f32) -> Self {
        let rad = degrees.to_radians();
        let (s, c) = rad.sin_cos();
        rows([
            0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.0, 0.0, //
            0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0.0, 0.0, //
            0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072, 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ])
    }

    /// The matrix applied to one straight-alpha RGBA sample. This is the
    /// CPU-side twin of the WGSL body: the software engine and the tests
    /// read the same maths.
    pub fn apply(&self, rgba: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0; 4];
        for (row, o) in self.m.chunks_exact(5).zip(out.iter_mut()) {
            *o = rgba[0] * row[0]
                + rgba[1] * row[1]
                + rgba[2] * row[2]
                + rgba[3] * row[3]
                + row[4];
        }
        out
    }
}

/// The colour-matrix stage: a 4x4 matrix and per-row offsets, over straight alpha.
pub const COLOR_MATRIX_WGSL: &str = r#"
// pass-uniforms: ColorMatrixUniforms
struct ColorMatrixUniforms {
    r: vec4<f32>,  // row r: the four input coefficients
    g: vec4<f32>,  // row g
    b: vec4<f32>,  // row b
    a: vec4<f32>,  // row a
    o: vec4<f32>,  // per-row offsets (r, g, b, a)
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: ColorMatrixUniforms) {
    let c = (*payload).color;
    // Straight alpha: divide the premultiplied payload back out, guarding
    // the fully transparent texel (its colour is zero and stays zero).
    let a = c.a;
    let straight = vec4<f32>(c.rgb / max(a, 1e-6), a);
    let m = mat4x4<f32>(u.r.xyzw, u.g.xyzw, u.b.xyzw, u.a.xyzw);
    let out = m * straight + u.o;
    // Re-premultiply: the pipeline stores premultiplied.
    (*payload).color = vec4<f32>(out.rgb * out.a, out.a);
}
"#;

impl Pass for ColorMatrix {
    fn stage(&self) -> riode::foundation::pass::StageId {
        riode::foundation::pass::StageId::of("color-matrix")
    }


    fn uniform_size(&self) -> usize {
        96
    }

    fn space(&self) -> Space {
        Space::Gamma
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        for (lane, row) in self.m.chunks_exact(5).enumerate() {
            write_lanes(buffer, lane * 4, &[row[0], row[1], row[2], row[3]]);
        }
        // The offsets lane sits after the four rows: each row's 5th entry.
        write_lanes(buffer, 16, &[self.m[4], self.m[9], self.m[14], self.m[19]]);
    }
}

#[cfg(test)]
mod color_matrix_tests {
    use super::*;

    const EPS: f32 = 1e-4;

    fn close(a: [f32; 4], b: [f32; 4], what: &str) {
        for i in 0..4 {
            assert!((a[i] - b[i]).abs() < EPS, "{what}: {a:?} vs {b:?} at {i}");
        }
    }

    #[test]
    fn identity_is_the_identity() {
        let m = ColorMatrix::identity();
        close(m.apply([0.3, 0.5, 0.7, 1.0]), [0.3, 0.5, 0.7, 1.0], "identity");
        close(m.apply([0.0, 0.0, 0.0, 0.0]), [0.0, 0.0, 0.0, 0.0], "identity black");
    }

    #[test]
    fn grayscale_maps_every_pixel_to_luma() {
        let m = ColorMatrix::grayscale();
        let out = m.apply([1.0, 0.0, 0.0, 1.0]);
        close(out, [0.213, 0.213, 0.213, 1.0], "red to luma");
        let same = m.apply([0.5, 0.5, 0.5, 1.0]);
        close(same, [0.5, 0.5, 0.5, 1.0], "grey stays");
    }

    #[test]
    fn saturate_one_is_identity_on_the_reference_matrix() {
        let m = ColorMatrix::saturate(1.0);
        close(m.apply([0.2, 0.4, 0.6, 1.0]), [0.2, 0.4, 0.6, 1.0], "saturate(1)");
    }

    #[test]
    fn brightness_scales_the_colour_but_not_the_alpha() {
        let m = ColorMatrix::brightness(0.5);
        close(m.apply([1.0, 0.6, 0.2, 0.7]), [0.5, 0.3, 0.1, 0.7], "brightness");
    }

    #[test]
    fn invert_one_is_the_negative() {
        let m = ColorMatrix::invert(1.0);
        close(m.apply([0.25, 0.5, 0.75, 1.0]), [0.75, 0.5, 0.25, 1.0], "invert(1)");
    }

    #[test]
    fn contrast_one_is_identity_and_zero_is_mid_grey() {
        let a = ColorMatrix::contrast(1.0).apply([0.2, 0.4, 0.6, 1.0]);
        close(a, [0.2, 0.4, 0.6, 1.0], "contrast(1)");
        let b = ColorMatrix::contrast(0.0).apply([0.2, 0.4, 0.6, 1.0]);
        close(b, [0.5, 0.5, 0.5, 1.0], "contrast(0)");
    }

    #[test]
    fn hue_rotate_keeps_luma_stable_on_the_axis() {
        // A grey pixel sits on the rotation axis and must not move.
        let m = ColorMatrix::hue_rotate(90.0);
        close(m.apply([0.5, 0.5, 0.5, 1.0]), [0.5, 0.5, 0.5, 1.0], "grey axis");
        // Red rotates toward ... the reference matrix's answer at 90°.
        let out = m.apply([1.0, 0.0, 0.0, 1.0]);
        close(out, [0.0, 0.356, -0.574, 1.0], "red at 90");
    }

    #[test]
    fn compose_applies_members_left_to_right() {
        // grayscale ∘ saturate(1) ∘ hue-rotate: a red pixel ends at its
        // luma, because the final stage grays whatever arrived.
        let chain = ColorMatrix::grayscale()
            .compose(&ColorMatrix::saturate(0.5))
            .compose(&ColorMatrix::hue_rotate(90.0));
        let out = chain.apply([1.0, 0.0, 0.0, 1.0]);
        // Applying the chain to red = graying the hue-rotated red — the
        // matrix product applies the leftmost function last, which is what
        // CSS's left-to-right order means in operator order.
        let stepped = ColorMatrix::hue_rotate(90.0)
            .apply(ColorMatrix::saturate(0.5).apply(ColorMatrix::grayscale().apply([1.0, 0.0, 0.0, 1.0])));
        close(out, stepped, "compose equals the stepped application");
    }

    #[test]
    fn uniforms_pack_four_rows_of_four() {
        let m = ColorMatrix::brightness(2.0);
        let mut buf = [0u8; 96];
        m.write_uniforms(&Geo::default(), &mut buf);
        let lanes: Vec<f32> = buf
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(lanes[0], 2.0, "row r, col r");
        assert_eq!(lanes[5], 2.0, "row g, col g");
        assert_eq!(lanes[10], 2.0, "row b, col b");
        assert_eq!(lanes[15], 1.0, "alpha row, col a");
        assert_eq!(lanes[16], 0.0, "offset r");
        assert_eq!(lanes[19], 0.0, "offset a");
    }
}
