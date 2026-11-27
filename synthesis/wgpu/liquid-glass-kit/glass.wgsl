// Responsibility: `DnV1eX/LiquidGlassKit` Metal fragment converted to WGSL for riode's
// single-pass composite stage.
//
// VERBATIM, statement for statement, from
// `liquid/LiquidGlassKit/Sources/LiquidGlassKit/LiquidGlassFragment.metal`:
// `superellipseCornerSDF`, `roundedRectangleSDF` and its corner/interior split,
// `smoothUnion`, `primaryShapeSDF`, `computeSurfaceNormal` (including its component-wise
// `dfdx`/`dfdy` epsilon and the `* 1.414213562 * 1000` scaling, kept even though it
// leaves the vector unnormalised), the Snell `depthRatio`/`incidentAngle`/
// `transmittedAngle`/`edgeShiftFactor` chain, `sampleWithDispersion`, and the Fresnel and
// glare expressions with their full `srgbToLch`/`lchToSrgb` round trip, LCH lightness and
// chroma lifts, `isFarSide` band and mixed weight.
//
// GLUE (see synthesis/wgpu/README.md):
//  1. The captured background texture becomes `backdrop_tex`; the MPS Gaussian blur of that
//     capture becomes five bilinear taps in this pass. `sampleWithDispersion` keeps its
//     own per-channel index offsets.
//  2. `contentsScale` is pinned to 1 and every length arrives pre-multiplied by the DPR;
//     `resolution` is the surface's device extent, because the original normalises its
//     field by the height of the view the glass sits in.
//  3. `vUV`-equivalent coordinates come from `abs_pos`, which also covers a nested layer,
//     where `sample_pos` is target-local rather than surface-absolute.
//  4. The 16-rectangle array is one element slot plus one optional merge slot.
//  5. The D65<->D50 adaptation matrices are dropped because `whiteReference` is D65 in
//     the original, which makes both adaptations untaken branches.
//  6. The reference samples a UNORM texture and converts to LCH from gamma-encoded sRGB;
//     riode's sRGB target hands back linear values, so `kit_backdrop` re-encodes on read
//     and the result is linearised again before compositing.
//  7. `hsvToRgb`, `vectorToRainbowColor` and `superellipseSDF` are debug-only or
//     unreachable in the original and are not ported.

// pass-uniforms: KitGlassUniforms

struct KitGlassUniforms {
    box: vec4<f32>, // half_w, half_h, corner radius px, corner roundness exponent
    optics: vec4<f32>, // thickness px, refractive index, dispersion strength, merge smoothness
    rim: vec4<f32>, // fresnel distance range, fresnel intensity, fresnel edge sharpness, tint r
    rim2: vec4<f32>, // tint g, tint b, tint a, backdrop blur sigma (logical px)
    glare: vec4<f32>, // glare distance range, angle convergence, opposite bias, intensity
    glare2: vec4<f32>, // glare edge sharpness, glare direction offset, -, -
    rect1: vec4<f32>, // second rectangle (x, y, w, h) device px; w <= 0 disables it
};

// Refractive indices for chromatic dispersion, as the original declares them.
const KIT_IOR_RED: f32 = 1.0 - 0.02;
const KIT_IOR_GREEN: f32 = 1.0;
const KIT_IOR_BLUE: f32 = 1.0 + 0.02;
const KIT_PI: f32 = 3.141592653589793;

// --- Colour space ----------------------------------------------------------------

/// The original converts gamma-encoded sRGB to LCH and back. riode's sRGB target samples
/// linear, so the ports recover the reference's space at the texture boundary.
fn kit_encode(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return 12.92 * c;
    }
    return 1.055 * pow(c, 0.41666666666) - 0.055;
}

fn kit_decode(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

// --- Shape, verbatim ---------------------------------------------------------------

/// `superellipseCornerSDF`: parametric rounding for rectangles.
fn kit_superellipse_corner(p_in: vec2<f32>, radius: f32, exponent: f32) -> f32 {
    let p = abs(p_in);
    let value = pow(pow(p.x, exponent) + pow(p.y, exponent), 1.0 / exponent);
    return value - radius;
}

/// `roundedRectangleSDF`: a box with superellipse corners inside `cornerRadius` of each
/// edge, and the standard rounded-box formula everywhere else.
fn kit_rounded_rectangle_sdf(
    fragment: vec2<f32>,
    rect: vec4<f32>,
    corner_radius: f32,
    roundness: f32,
) -> f32 {
    let rect_center = rect.xy + rect.zw * 0.5;
    let p = fragment - rect_center;
    let half_extents = rect.zw * 0.5;
    let edge = abs(p) - half_extents;
    if (edge.x > -corner_radius && edge.y > -corner_radius) {
        let corner_center = sign(p) * (half_extents - vec2<f32>(corner_radius));
        return kit_superellipse_corner(p - corner_center, corner_radius, roundness);
    }
    return min(max(edge.x, edge.y), 0.0) + length(max(edge, vec2<f32>(0.0)));
}

/// `smoothUnion`: the polynomial smoothing that keeps a morph seamless.
fn kit_smooth_union(a: f32, b: f32, smoothness: f32) -> f32 {
    let hermite = clamp(0.5 + 0.5 * (b - a) / smoothness, 0.0, 1.0);
    return mix(b, a, hermite) - smoothness * hermite * (1.0 - hermite);
}

/// `primaryShapeSDF`: every active rectangle united, each distance normalised by
/// `resolution.y` -- the extent of the view the glass sits in, which here is the surface,
/// exactly as upstream's is the whole window.
fn kit_primary_shape(fragment: vec2<f32>, u: KitGlassUniforms, dp: f32, resolution_y: f32) -> f32 {
    var combined = kit_rounded_rectangle_sdf(
        fragment,
        vec4<f32>(0.0, 0.0, u.box.x * 2.0, u.box.y * 2.0) * dp,
        u.box.z * dp,
        u.box.w,
    ) / resolution_y;
    if (u.rect1.z > 0.0 && u.rect1.w > 0.0) {
        let other = kit_rounded_rectangle_sdf(fragment, u.rect1 * dp, u.box.z * dp, u.box.w)
            / resolution_y;
        combined = kit_smooth_union(combined, other, u.optics.w);
    }
    return combined;
}

/// `computeSurfaceNormal`: an adaptive finite-difference normal, with the epsilon taken
/// per axis from the pixel derivatives. The `1.414213562 * 1000` scale is the original's
/// compensation for the `resolution.y` normalisation, not a normalisation itself.
fn kit_surface_normal(fragment: vec2<f32>, u: KitGlassUniforms, dp: f32, resolution_y: f32) -> vec2<f32> {
    let epsilon = vec2<f32>(
        max(abs(dpdx(fragment.x)), 0.0001),
        max(abs(dpdy(fragment.y)), 0.0001),
    );
    let dx = kit_primary_shape(fragment + vec2<f32>(epsilon.x, 0.0), u, dp, resolution_y)
        - kit_primary_shape(fragment - vec2<f32>(epsilon.x, 0.0), u, dp, resolution_y);
    let dy = kit_primary_shape(fragment + vec2<f32>(0.0, epsilon.y), u, dp, resolution_y)
        - kit_primary_shape(fragment - vec2<f32>(0.0, epsilon.y), u, dp, resolution_y);
    let gradient = vec2<f32>(dx, dy) / (2.0 * epsilon);
    return gradient * 1.414213562 * 1000.0;
}

// --- Backdrop ----------------------------------------------------------------------

/// Straight-alpha, gamma-encoded sample of the capture the original reads.
fn kit_backdrop(position: vec2<f32>, sigma: f32) -> vec4<f32> {
    let uv = clamp(capture_uv(position), vec2<f32>(0.0), vec2<f32>(1.0));
    // Level 0 is the sharp capture, so an unstated sigma reads sharp and any other picks
    // the level the chain built for exactly that much Gaussian.
    let lod = blur_lod(sigma);
    let c = textureSampleLevel(backdrop_tex, pass_sampler, uv, lod);
    // 1e-5, not 1/255: the intermediates are Rgba16Float, so alpha below one 8-bit step is
    // genuine -- and dividing by a larger floor than the true alpha darkens the haze outside
    // a blurred silhouette into a fringe.
    let a = max(c.a, 1e-5);
    let rgb = c.rgb / a;
    return vec4<f32>(kit_encode(rgb.x), kit_encode(rgb.y), kit_encode(rgb.z), c.a);
}

/// `sampleWithDispersion`, verbatim: one refractive index per channel, red least deviated.
///
/// The MPS Gaussian over the capture is the engine's backdrop pre-pass, declared by the
/// stage through `backdrop_blur()`, so each channel here is one level-0 tap.
fn kit_sample_with_dispersion(
    position: vec2<f32>,
    offset: vec2<f32>,
    dispersion: f32,
    sigma: f32,
) -> vec3<f32> {
    let red = kit_backdrop(position + offset * (1.0 - (KIT_IOR_RED - 1.0) * dispersion), sigma);
    let green = kit_backdrop(position + offset * (1.0 - (KIT_IOR_GREEN - 1.0) * dispersion), sigma);
    let blue = kit_backdrop(position + offset * (1.0 - (KIT_IOR_BLUE - 1.0) * dispersion), sigma);
    return vec3<f32>(red.r, green.g, blue.b);
}

// --- Colour, verbatim --------------------------------------------------------------

fn kit_linearize(channel: f32) -> f32 {
    if (channel > 0.04045) {
        return pow((channel + 0.055) / 1.055, 2.4);
    }
    return channel / 12.92;
}

fn kit_gamma(linear: f32) -> f32 {
    if (linear <= 0.0031308) {
        return 12.92 * linear;
    }
    return 1.055 * pow(linear, 0.41666666666) - 0.055;
}

fn kit_srgb_to_xyz(srgb: vec3<f32>) -> vec3<f32> {
    let r = kit_linearize(srgb.x);
    let g = kit_linearize(srgb.y);
    let b = kit_linearize(srgb.z);
    return vec3<f32>(
        0.4124 * r + 0.3576 * g + 0.1805 * b,
        0.2126 * r + 0.7152 * g + 0.0722 * b,
        0.0193 * r + 0.1192 * g + 0.9505 * b,
    );
}

fn kit_xyz_to_srgb(xyz: vec3<f32>) -> vec3<f32> {
    let r = 3.2406255 * xyz.x - 1.537208 * xyz.y - 0.4986286 * xyz.z;
    let g = -0.9689307 * xyz.x + 1.8757561 * xyz.y + 0.0415175 * xyz.z;
    let b = 0.0557101 * xyz.x - 0.2040211 * xyz.y + 1.0569959 * xyz.z;
    return vec3<f32>(kit_gamma(r), kit_gamma(g), kit_gamma(b));
}

fn kit_lab_nonlinear(normalized: f32) -> f32 {
    if (normalized > 0.00885645167) {
        return pow(normalized, 1.0 / 3.0);
    }
    return 7.78703703704 * normalized + 0.13793103448;
}

/// `srgbToLch`, with the D65 white point the original's `whiteReference` resolves to.
fn kit_srgb_to_lch(srgb: vec3<f32>) -> vec3<f32> {
    let xyz = kit_srgb_to_xyz(srgb);
    let scaled = vec3<f32>(
        kit_lab_nonlinear(xyz.x / 0.95045592705),
        kit_lab_nonlinear(xyz.y),
        kit_lab_nonlinear(xyz.z / 1.08905775076),
    );
    let lab = vec3<f32>(
        116.0 * scaled.y - 16.0,
        500.0 * (scaled.x - scaled.y),
        200.0 * (scaled.y - scaled.z),
    );
    return vec3<f32>(lab.x, length(lab.yz), atan2(lab.z, lab.y) * (180.0 / KIT_PI));
}

fn kit_lch_nonlinear(transformed: f32) -> f32 {
    if (transformed > 0.206897) {
        return transformed * transformed * transformed;
    }
    return 0.12841854934 * (transformed - 0.137931034);
}

/// `lchToSrgb`: unwrap the cylinder, LAB to XYZ, D65 back to linear RGB, compand.
fn kit_lch_to_srgb(lch: vec3<f32>) -> vec3<f32> {
    let hue = lch.z * (KIT_PI / 180.0);
    let lab = vec3<f32>(lch.x, lch.y * cos(hue), lch.y * sin(hue));
    let white = (lab.x + 16.0) / 116.0;
    let xyz = vec3<f32>(
        0.95045592705 * kit_lch_nonlinear(white + lab.y / 500.0),
        kit_lch_nonlinear(white),
        1.08905775076 * kit_lch_nonlinear(white - lab.z / 200.0),
    );
    return kit_xyz_to_srgb(xyz);
}

fn kit_vector_to_angle(vector: vec2<f32>) -> f32 {
    let angle = atan2(vector.y, vector.x);
    if (angle < 0.0) {
        return angle + 2.0 * KIT_PI;
    }
    return angle;
}

// --- Fragment ----------------------------------------------------------------------

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    u: KitGlassUniforms,
) -> vec4<f32> {
    // `sample_pos` is the payload's device-absolute position: the same in every phase.
    let abs_pos = sample_pos;
    // Lengths arrive in logical px (`Geo` carries no DPR); the element is device px.
    let dp = geo.dpr;
    // `blurRadius` from the material's own lane, in the device px the capture's levels are
    // measured in.
    let sigma = u.rim2.w * dp;
    // The original normalises its field by `uniforms.resolution.y` -- the view the glass
    // sits in, not the glass itself. Substituting the element's own height here (as an
    // earlier pass did) inflates the gradient by view_h / element_h, because the
    // `* 1414` compensation downstream assumes a view-sized denominator.
    let resolution = vec2<f32>(geo.surface_w, geo.surface_h);
    let fragment = abs_pos - vec2<f32>(geo.x, geo.y);
    let shape_distance = kit_primary_shape(fragment, u, dp, resolution.y);
    let thickness = u.optics.x * dp;
    let tint = vec3<f32>(u.rim.w, u.rim2.x, u.rim2.y);
    let tint_alpha = clamp(u.rim2.z, 0.0, 1.0);

    var color = vec3<f32>(0.0);

    if (shape_distance < 0.005) {
        // Depth inside the silhouette, in px, from the true-distance field.
        let depth = -shape_distance * resolution.y;
        let depth_ratio = 1.0 - depth / max(thickness, 1.0e-3);
        let incident = asin(clamp(pow(max(depth_ratio, 0.0), 2.0), 0.0, 1.0));
        let transmitted = asin(clamp(sin(incident) / max(u.optics.y, 1.0e-3), -1.0, 1.0));
        var edge_shift = -tan(transmitted - incident);
        if (depth >= thickness) {
            edge_shift = 0.0;
        }

        if (edge_shift <= 0.0) {
            let straight = kit_backdrop(abs_pos, sigma);
            color = mix(straight.rgb, tint, tint_alpha * 0.8);
        } else {
            let normal = kit_surface_normal(fragment, u, dp, resolution.y);
            // Scale/aspect corrected: `resolution.y / (logicalResolution.x * contentsScale)`
            // collapses to `resolution.y / resolution.x` with `contentsScale` pinned to 1.
            // The offset is authored in UV, and `backdrop_tex` is the whole surface, so UV to px
            // is the surface extent.
            let aspect = vec2<f32>(resolution.y / max(resolution.x, 1.0), 1.0);
            let dims = capture_size();
            let offset = -normal * edge_shift * 0.05 * aspect * dims;
            let refracted = kit_sample_with_dispersion(abs_pos, offset, u.optics.z, sigma);
            color = mix(refracted, tint, tint_alpha * 0.8);

            // Fresnel: an LCH lightness lift, weighted by the gradient's length. The
            // original does not clamp the mixed weight, and neither does this.
            let fresnel_value = clamp(
                pow(
                    1.0 + shape_distance * resolution.y / 1500.0
                        * pow(500.0 / max(u.rim.x, 1.0e-3), 2.0) + u.rim.z,
                    5.0,
                ),
                0.0,
                1.0,
            );
            let fresnel_base = mix(vec3<f32>(1.0), tint, tint_alpha * 0.5);
            var fresnel_lch = kit_srgb_to_lch(fresnel_base);
            fresnel_lch.x = min(fresnel_lch.x + 20.0 * fresnel_value * u.rim.y, 100.0);
            color = mix(
                color,
                kit_lch_to_srgb(fresnel_lch),
                fresnel_value * u.rim.y * 0.7 * length(normal),
            );

            // Glare: directional, LCH-boosted in lightness and chroma.
            let glare_geometry = clamp(
                pow(
                    1.0 + shape_distance * resolution.y / 1500.0
                        * pow(500.0 / max(u.glare.x, 1.0e-3), 2.0) + u.glare2.x,
                    5.0,
                ),
                0.0,
                1.0,
            );
            let glare_angle =
                (kit_vector_to_angle(normalize(normal + vec2<f32>(1.0e-6))) - KIT_PI / 4.0
                    + u.glare2.y) * 2.0;
            // `isFarSide` swaps the near side's 1.2 for `1.2 * bias`; the two half-turn
            // bands in the original are the same test.
            var side_gain = 1.2;
            if (glare_angle > KIT_PI * 1.5 && glare_angle < KIT_PI * 3.5) {
                side_gain = 1.2 * u.glare.z;
            }
            if (glare_angle < -KIT_PI * 0.5) {
                side_gain = 1.2 * u.glare.z;
            }
            var angular = (0.5 + sin(glare_angle) * 0.5) * side_gain * u.glare.w;
            angular = clamp(pow(max(angular, 0.0), 0.1 + u.glare.y * 2.0), 0.0, 1.0);

            let glare_base = mix(refracted, tint, tint_alpha * 0.5);
            var glare_lch = kit_srgb_to_lch(glare_base);
            glare_lch.x = min(glare_lch.x + 150.0 * angular * glare_geometry, 120.0);
            glare_lch.y = glare_lch.y + 30.0 * angular * glare_geometry;
            color = mix(
                color,
                kit_lch_to_srgb(glare_lch),
                angular * glare_geometry * length(normal),
            );
        }
    }

    // Boundary anti-aliasing, verbatim: the original mixes to zero on both channels.
    let coverage = 1.0 - smoothstep(-0.01, 0.005, shape_distance);
    if (coverage <= 0.0) {
        return src_col;
    }

    let glass = vec3<f32>(kit_decode(color.x), kit_decode(color.y), kit_decode(color.z)) * coverage;
    let output_rgb = src_col.rgb + glass * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: KitGlassUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
