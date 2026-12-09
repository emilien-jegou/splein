// Responsibility: `medfa12/liquid-glass-react-native` macOS 26 GLSL converted to WGSL for
// riode's single-pass composite stage.
//
// VERBATIM, statement for statement, from
// `liquid/liquid-glass-react-native/src/liquid_glass.glsl` (`main()` and every helper it
// reaches): `supercircleSDF` with its analytic gradient and inradius clamp, `lensCurve`,
// `refractLobe`, `blurLOD`, `blurRampRadius`, `shadowFalloff` (the degree-7 `erfc`
// polynomial and its decoded coefficients), `glassHighlight`, `gradeUnpremultiplied`,
// `diffusionCurve` and its three staggered rates (`dRefract` 0.55, `dBlur` 1.30,
// `dBody` 1.60) plus the `animHalf` grow-in, `adaptiveLumaCurve`,
// `applyAdaptiveLuminosity`, `applySaturation`, `applyTint`, `applyEdgeLine`, `aaStep`,
// the 7-tap opposed dispersion with its `(0.5, 1/3, 0.5)` normalisers, and `main`'s own
// order: inner lobe, outer lobe cross-fade, aberration, average colour, grade, adaptive,
// saturation, tint, face opacity, bleed, shadow, composite, HDR clamp, edge fade,
// coverage, rim glint, edge line.
//
// GLUE (see synthesis/wgpu/README.md). Every item below is about the host, never the
// optics:
//  1. `textureLod(uBackdrop, uv, blurLOD(r))` becomes a level-0 tap of a snapshot the
//     engine pre-blurred with the same radius (`backdrop_blur`). A mip chain is a box
//     filter per level sampled bilinearly between levels, so at this radius it resolves
//     into ~16 px facets: pixelation, not frost. `blurLOD`/`blurRampRadius` are therefore
//     folded into the stage's sigma and `rn_blur_lod`/`rn_blur_ramp` are gone.
//  2. `backdropAverageColor` reads the top mip; so does `rn_tap_average`.
//  3. The reference reads a UNORM backdrop and grades in that space. riode's target is
//     `Rgba8UnormSrgb`, so the sample arrives linear: `rn_tap` re-encodes at the
//     boundary, and the result is linearised again before compositing. Without this the
//     colour matrices add their +0.128 biases in the wrong space.
//  4. `vUV` and `vBackdropUV` are the element-local and absolute positions the vertex
//     stage computed. Both are derived here from `abs_pos`, which also covers a nested
//     layer, where `sample_pos` is target-local rather than surface-absolute.
//  5. Point-denominated uniforms are authored against the element, so they scale by
//     `dp` to reach the device pixels `dist` is measured in.
//  6. `discard` becomes a transparent return; the premultiplied composite is ours.
//  7. Not ported: the macOS 27 subsystems (`ringShadow`, `keyFillHighlight`,
//     `blurFill`), which this shader's own recipe leaves at zero -- they are 27's
//     subject and are ported in full there; and the interaction paths (`applyPressLight`,
//     `dragDeform`'s vector, `uPressScale`, `uPressGlint`), whose state riode does not
//     feed this stage.

// pass-uniforms: Rn26GlassUniforms

struct Rn26GlassUniforms {
    box: vec4<f32>, // half_w, half_h, uExponent, uScaleRef
    refract: vec4<f32>, // uInnerRefractAmount, uInnerRefractInvHeight, uOuterRefractAmount, uOuterRefractInvHeight
    refract2: vec4<f32>, // uRefractOpacity, uComplexRefraction, uRefractThreshold.xy
    displacement_mat: vec4<f32>, // .xy = row 0, .zw = row 1
    refract_angle: vec4<f32>, // uRefractAngle.xy, uAberrationAmount, uAberrationInvHeight
    aberration: vec4<f32>, // uAberrationOffset, uAberrationAngle.xy, uBlurRadius
    blur_dist: vec4<f32>, // uBlurDist
    blur_alpha: vec4<f32>, // uBlurAlpha
    bleed: vec4<f32>, // uEdgeBleedAmount, uEdgeBleedInvHeight, uEdgeBleedBlurRadius, uEdgeBleedOpacity
    bleed2: vec4<f32>, // uEdgeBleedDist.xy, uBleedDarken.xy
    edge: vec4<f32>, // uEdgeRange.xy, uEdgeOpacity.xy
    light: vec4<f32>, // uLightDir.xy, uHighlightThreshold, uHighlightHeight
    light2: vec4<f32>, // uHighlightSoftness, uHighlightIntensity, uRimGlintGain, uRimGlintTau
    shadow: vec4<f32>, // uShadowAmount, uShadowInvHeight, uShadowOffset.xy
    shadow2: vec4<f32>, // uShadowBlurRadius, uShadowInvRadius, uShadowOpacity, uShadowContribution
    misc: vec4<f32>, // uShadowDistOffset, uFaceOpacity, uDiffusion, uEdgeLineOpacity
    misc2: vec4<f32>, // uEdgeLineWidth, uAdaptiveAmount, uSaturation, uTintAmount
    tint: vec4<f32>, // uTintColor, uReduceTransparency
    face_cm0: vec4<f32>,
    face_cm1: vec4<f32>,
    face_cm2: vec4<f32>,
    bleed_cm0: vec4<f32>,
    bleed_cm1: vec4<f32>,
    bleed_cm2: vec4<f32>,
    shadow_cm0: vec4<f32>,
    shadow_cm1: vec4<f32>,
    shadow_cm2: vec4<f32>,
    hdr: vec4<f32>, // uClampLimit, uPreserveHue, uSDRWhite, uEDRScale
};

const RN_TINY: f32 = 1.0e-6;
const RN_EPS: f32 = 1.0e-4;
/// Rec.709, decoded verbatim from `tile_average_luma`'s fp16 immediates.
const RN_LUMA: vec3<f32> = vec3<f32>(0.212646, 0.715332, 0.072205);
/// `luminanceColorMap.png` as a closed form.
const RN_LUM_LO: f32 = 0.3490;
const RN_LUM_HI: f32 = 0.8000;
const RN_LUM_K: f32 = 10.25;
const RN_LUM_MID: f32 = 0.5;

// --- Colour space ----------------------------------------------------------------

/// The reference's backdrop texture is UNORM, so the grades below were fitted on
/// gamma-encoded values. riode samples an sRGB target and has to recover that space.
fn rn_to_srgb(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return 12.92 * c;
    }
    return 1.055 * pow(c, 0.41666666666) - 0.055;
}

fn rn_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn rn_to_srgb3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(rn_to_srgb(c.x), rn_to_srgb(c.y), rn_to_srgb(c.z));
}

fn rn_to_linear3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(rn_to_linear(c.x), rn_to_linear(c.y), rn_to_linear(c.z));
}

// --- Shape, verbatim -------------------------------------------------------------

struct RnSdf {
    dist: f32,
    normal: vec2<f32>,
};

/// Apple's `supercircle_sdf`. The gradient vanishes at the exact centre, so the naive
/// `f/|grad|` explodes there; the inradius clamp is the original's guard.
fn rn_supercircle(p: vec2<f32>, half_size: vec2<f32>, n: f32) -> RnSdf {
    let q = p / half_size;
    let a = max(abs(q), vec2<f32>(RN_TINY));
    let s = pow(a.x, n) + pow(a.y, n);
    let f = pow(s, 1.0 / n) - 1.0;
    let k = pow(s, 1.0 / n - 1.0);
    let g = k * sign(q) * vec2<f32>(pow(a.x, n - 1.0), pow(a.y, n - 1.0)) / half_size;
    let gl = max(length(g), RN_TINY);
    let inradius = min(half_size.x, half_size.y);
    var out: RnSdf;
    out.dist = clamp(f / gl, -inradius, inradius * 4.0);
    out.normal = g / gl;
    return out;
}

/// The upper arc of a unit circle: displacement is strongest at the rim and decays to
/// zero toward the centre along a circular arc.
fn rn_lens_curve(t_in: f32) -> f32 {
    let t = clamp(t_in, 0.0, 1.0);
    return clamp(sqrt(max((2.0 - t) * t, 0.0)), 0.0, 1.0);
}

/// Displacement magnitude for one refraction lobe. `amount` and `dist` share a space.
fn rn_refract_lobe(d: f32, amount: f32, inv_height: f32, offset: f32) -> f32 {
    let t = clamp((-d - offset) * inv_height, 0.0, 1.0);
    return amount - rn_lens_curve(t) * amount;
}

/// The snapshot frosted by `sigma`, which is what the reference's `blurLOD` tap asked the
/// engine for. `backdrop_blurred` owns the radius-to-level mapping and keeps every level
/// band-limited, so this port states a sigma and nothing else. The colour comes back
/// premultiplied and gamma-encoded, which is what the reference's sampler handed its shader
/// (`RN_TINY` guards a zero-coverage tap).
fn rn_tap(uv_in: vec2<f32>, sigma: f32) -> vec4<f32> {
    let premul = backdrop_blurred(uv_in, sigma);
    let a = premul.a;
    return vec4<f32>(rn_to_srgb3(premul.rgb / max(a, RN_TINY)) * a, a);
}

/// `backdropAverageColor`, verbatim: the top mip, which is the panel's mean.
fn rn_tap_average() -> vec3<f32> {
    let sz = capture_size();
    let top = floor(log2(max(sz.x, sz.y)));
    let premul = textureSampleLevel(backdrop_tex, pass_sampler, vec2<f32>(0.5), top);
    return rn_to_srgb3(premul.rgb / max(premul.a, RN_TINY));
}

/// Degree-7 minimax `0.5*erfc(x)` over [-2, 2]: the convolution of a step edge with a
/// Gaussian, so no blur pass is needed. Coefficients from the fp16 immediates.
fn rn_shadow_falloff(d: f32, inv_radius: f32) -> f32 {
    let u = clamp(0.25 * (d * inv_radius) + 0.5, 0.0, 1.0);
    let x = 4.0 * u - 2.0;
    let x2 = x * x;
    var p = 0.002954;
    p = p * x2 - 0.034460;
    p = p * x2 + 0.168210;
    p = p * x2 - 0.560550;
    return p * x + 0.5;
}

/// Port of `sdf_glass_highlight`. `dist` must already be true-distance normalised, which
/// `rn_supercircle` does and the displacement path deliberately does not.
fn rn_glass_highlight(dist: f32, normal: vec2<f32>, u: Rn26GlassUniforms, dp: f32) -> f32 {
    let height = u.light.w * dp;
    let t = clamp(dist / max(height, RN_TINY), 0.0, 1.0);
    var hard = 0.0;
    if (t < 1.0) {
        hard = 1.0;
    }
    let band = mix(hard, 1.0 - t, clamp(u.light2.x, 0.0, 1.0));
    let w = max(fwidth(dist), RN_EPS);
    let inner = clamp(dist / w + 0.5, 0.0, 1.0);
    let outer = clamp((height - dist) / w + 0.5, 0.0, 1.0);
    let mask = inner * band * outer;
    let ndotl = dot(u.light.xy, normal);
    let spec = clamp((ndotl - u.light.z) / max(1.0 - u.light.z, RN_EPS), 0.0, 1.0);
    var v = mask * spec;
    if (dist < -5.0) {
        v = 0.0;
    }
    return v * u.light2.y;
}

/// Unpremultiply, flush denormals, then apply a 3x4 matrix (row `.xyz`, bias in `.w`).
fn rn_grade(c: vec4<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> {
    let a = max(c.a, RN_TINY);
    var rgb = c.rgb / a;
    rgb *= step(vec3<f32>(RN_TINY), abs(rgb));
    return vec3<f32>(
        dot(rgb, r0.xyz) + r0.w,
        dot(rgb, r1.xyz) + r1.w,
        dot(rgb, r2.xyz) + r2.w,
    );
}

/// `luminanceColorMap.png`, closed form: the logistic's finite range renormalised at the
/// clamp points.
fn rn_adaptive_luma_curve(l: f32) -> f32 {
    let t = 1.0 / (1.0 + exp(-RN_LUM_K * (l - RN_LUM_MID)));
    let t0 = 1.0 / (1.0 + exp(RN_LUM_K * RN_LUM_MID));
    let t1 = 1.0 / (1.0 + exp(-RN_LUM_K * (1.0 - RN_LUM_MID)));
    let clamped = clamp((t - t0) / max(t1 - t0, RN_EPS), 0.0, 1.0);
    return RN_LUM_LO + (RN_LUM_HI - RN_LUM_LO) * clamped;
}

fn rn_apply_adaptive_luminosity(c: vec3<f32>, avg_luma: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return c;
    }
    let luma_target = rn_adaptive_luma_curve(avg_luma);
    let l = dot(c, RN_LUMA);
    return mix(c, c * (luma_target / max(l, RN_EPS)), clamp(amount, 0.0, 1.0));
}

/// Recipe `saturation`; 0 is the "unset" sentinel, not a full desaturation.
fn rn_apply_saturation(c: vec3<f32>, s: f32) -> vec3<f32> {
    if (s <= 0.0) {
        return c;
    }
    return mix(vec3<f32>(dot(c, RN_LUMA)), c, s);
}

/// `Glass.tint(_:)`: moves chroma toward the tint at constant luminance.
fn rn_apply_tint(c: vec3<f32>, tint: vec3<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return c;
    }
    let l = dot(c, RN_LUMA);
    let t_l = max(dot(tint, RN_LUMA), RN_EPS);
    return mix(c, tint * (l / t_l), clamp(amount, 0.0, 1.0));
}

/// The dark contact contour, centred on the boundary and applied after coverage so the
/// edge antialiasing does not eat it.
fn rn_apply_edge_line(rgb_in: vec3<f32>, dist: f32, u: Rn26GlassUniforms, dp: f32) -> vec3<f32> {
    if (u.misc.w <= 0.0) {
        return rgb_in;
    }
    let w = max(u.misc2.x * dp, 0.5);
    let f = 1.0 - smoothstep(0.0, w, abs(dist));
    return rgb_in * (1.0 - f * clamp(u.misc.w, 0.0, 1.0));
}

/// One-pixel analytic antialiasing: the whole AA strategy, no supersampling.
fn rn_aa_step(x: f32) -> f32 {
    let w = max(fwidth(x), RN_EPS);
    return clamp(x / w + 0.5, 0.0, 1.0);
}

/// `diffusionCurve`. The three staggered rates are what make glass condense rather than
/// fade: refraction leads, blur follows, body opacity lags.
fn rn_diffusion_curve(d: f32, power: f32) -> f32 {
    return pow(clamp(d, 0.0, 1.0), power);
}

// --- Fragment --------------------------------------------------------------------

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    u: Rn26GlassUniforms,
) -> vec4<f32> {
    let d01 = clamp(u.misc.z, 0.0, 1.0);
    if (d01 <= 0.0) {
        return src_col;
    }
    let d_refract = rn_diffusion_curve(d01, 0.55);
    let d_body = rn_diffusion_curve(d01, 1.60);

    // `sample_pos` is the payload's device-absolute position: the same in every phase.
    let abs_pos = sample_pos;
    let dims = capture_size();
    let texel = 1.0 / dims;
    let dp = geo.dpr;
    let half_size = u.box.xy * dp;
    // `blurRadius * min(half) / scaleRef` is the reference's own sigma in points; the chain
    // wants device px, so the same `dp` every other length goes through scales it.
    let sigma = u.aberration.w * min(u.box.x, u.box.y) / max(u.box.w, 1e-3) * dp;
    // Grow into place: 96% -> 100% of final size.
    let anim_half = half_size * mix(0.96, 1.0, rn_diffusion_curve(d01, 0.8));
    let scale = select(1.0, min(half_size.x, half_size.y) / max(u.box.w * dp, RN_EPS), u.box.w > 0.0);

    // `vUV`: element-local, origin at the centre. The original's Y runs up.
    let p = vec2<f32>(
        abs_pos.x - (geo.x + half_size.x),
        -(abs_pos.y - (geo.y + half_size.y)),
    );
    // `vBackdropUV`: the same point, absolute, normalised by the backdrop's extent.
    // The capture is not at the origin: `capture_uv` subtracts it. Dividing by the size
    // alone read a band of the snapshot from wherever the element happened to sit.
    let backdrop_uv = clamp(capture_uv(abs_pos), vec2<f32>(0.0), vec2<f32>(1.0));

    let sdf = rn_supercircle(p, anim_half, max(u.box.z, 2.0));
    let dist = sdf.dist;
    let normal = sdf.normal;

    // Push the normal through the rotation, then the 2x2 displacement matrix.
    let rot = vec2<f32>(
        dot(normal, vec2<f32>(u.refract_angle.x, -u.refract_angle.y)),
        dot(normal, vec2<f32>(u.refract_angle.y, u.refract_angle.x)),
    );
    let disp = vec2<f32>(
        dot(rot, u.displacement_mat.xy),
        dot(rot, u.displacement_mat.zw),
    );

    // ---- inner lobe ---------------------------------------------------------------
    let inner_mag = rn_refract_lobe(
        dist,
        u.refract.x * d_refract * scale * dp,
        u.refract.y / (scale * dp),
        0.0,
    );
    let inner_uv = backdrop_uv + inner_mag * disp * texel;
    var face_col = rn_tap(inner_uv, sigma);

    // ---- outer lobe: the two-sided part -------------------------------------------
    if (u.refract2.x > 0.0 && u.refract2.y > 0.5) {
        let outer_mag = rn_refract_lobe(
            dist,
            u.refract.z * d_refract * scale * dp,
            u.refract.w / (scale * dp),
            0.0,
        );
        let outer_uv = backdrop_uv + outer_mag * disp * texel;
        let outer_col = rn_tap(outer_uv, sigma);
        // Not a flat blend: the crossover ramps across [threshold0, threshold1].
        let span = (u.refract2.w - u.refract2.z) * dp;
        let t = clamp(
            (dist - u.refract2.z * dp) / select(span, RN_TINY, abs(span) < RN_TINY),
            0.0,
            1.0,
        );
        face_col = mix(face_col, outer_col, t * u.refract2.x);
    }

    // ---- chromatic aberration: 3 taps forward, 4 backward -------------------------
    if (u.refract_angle.z > 0.0) {
        let rot_a = vec2<f32>(
            dot(normal, vec2<f32>(u.aberration.y, -u.aberration.z)),
            dot(normal, vec2<f32>(u.aberration.z, u.aberration.y)),
        );
        let disp_a = vec2<f32>(
            dot(rot_a, u.displacement_mat.zw),
            dot(rot_a, u.displacement_mat.xy),
        );
        let off_a = disp_a
            * rn_refract_lobe(
                dist,
                u.refract_angle.z * dp,
                u.refract_angle.w / dp,
                u.aberration.x * dp,
            );
        var acc = vec3<f32>(0.0);
        var a_sum = 0.0;
        var w = 1.0;
        for (var i = 0; i < 3; i = i + 1) {
            let s = rn_tap(inner_uv + off_a * w * texel, sigma);
            let a = max(s.a, RN_TINY);
            acc.x += (s.r / a) * w;
            acc.y += (s.g / a) * (1.0 - w);
            a_sum += s.a;
            w -= 1.0 / 3.0;
        }
        var st = 0.0;
        for (var i = 0; i < 4; i = i + 1) {
            let s = rn_tap(inner_uv - off_a * st * texel, sigma);
            let a = max(s.a, RN_TINY);
            acc.y += (s.g / a) * (1.0 - st);
            acc.z += (s.b / a) * st;
            a_sum += s.a;
            st += 1.0 / 3.0;
        }
        acc *= vec3<f32>(0.5, 1.0 / 3.0, 0.5);
        face_col = vec4<f32>(acc, a_sum * (1.0 / 7.0));
    }

    // ---- grade, adaptive lift, saturation, tint -----------------------------------
    let avg_color = rn_tap_average();
    let avg_luma = dot(avg_color, RN_LUMA);

    if (u.tint.w > 0.0) {
        face_col = vec4<f32>(
            mix(face_col.rgb, avg_color * max(face_col.a, RN_TINY), clamp(u.tint.w, 0.0, 1.0)),
            face_col.a,
        );
    }

    var graded = rn_grade(face_col, u.face_cm0, u.face_cm1, u.face_cm2);
    graded = rn_apply_adaptive_luminosity(graded, avg_luma, u.misc2.y);
    graded = rn_apply_saturation(graded, u.misc2.z);
    graded = rn_apply_tint(graded, u.tint.rgb, u.misc2.w);
    let face = graded * (u.misc.y * d_body);

    // ---- edge bleed ---------------------------------------------------------------
    var bleed = vec3<f32>(0.0);
    var bleed_mask = 0.0;
    if (u.bleed.x > 0.0) {
        let bt = clamp((-dist) * (u.bleed.y / (scale * dp)), 0.0, 1.0);
        let bmag = (u.bleed.x - rn_lens_curve(bt) * u.bleed.x) * scale * dp;
        let bcol = rn_tap(backdrop_uv + bmag * disp * texel, sigma);
        bleed = rn_grade(bcol, u.bleed_cm0, u.bleed_cm1, u.bleed_cm2);
        bleed = bleed * u.bleed2.z + vec3<f32>(u.bleed2.w);
        // Inverted on purpose: `-dist` grows toward the centre, so a plain smoothstep
        // would saturate in the body and wash the whole element.
        let band = 1.0 - smoothstep(u.bleed2.x * dp * scale, u.bleed2.y * dp * scale, -dist);
        bleed_mask = band * u.bleed.w;
    }

    // ---- shadow: refracted too, and gated to outside the shape --------------------
    var shadow = vec3<f32>(0.0);
    var shadow_mask = 0.0;
    if (u.shadow2.w > RN_TINY) {
        let smag = rn_refract_lobe(dist, u.shadow.x * dp, u.shadow.y / dp, u.misc.x * dp);
        let suv = backdrop_uv + (smag * disp + u.shadow.zw * dp) * texel;
        let scol = rn_tap(suv, sigma);
        shadow = rn_grade(scol, u.shadow_cm0, u.shadow_cm1, u.shadow_cm2) * u.shadow2.w;
        var outside = 0.0;
        if (dist >= 0.0) {
            outside = 1.0;
        }
        shadow_mask = rn_shadow_falloff(dist, u.shadow2.y / (scale * dp)) * u.shadow2.z * outside;
    }

    // ---- composite ----------------------------------------------------------------
    var rgb = mix(face, bleed, vec3<f32>(bleed_mask));
    rgb = mix(rgb, shadow, vec3<f32>(shadow_mask));

    // ---- HDR tone holding ---------------------------------------------------------
    if (u.hdr.x > 0.0) {
        let peak = max(max(rgb.r, rgb.g), rgb.b) / max(u.hdr.z * u.hdr.w, RN_TINY);
        if (peak > u.hdr.x) {
            let k = u.hdr.x / peak;
            rgb = mix(min(rgb, vec3<f32>(u.hdr.x)), rgb * k, vec3<f32>(u.hdr.y));
        }
    }

    // ---- specular rim: added, not blended -----------------------------------------
    if (u.light2.y > 0.0) {
        rgb += vec3<f32>(rn_glass_highlight(-dist, normal, u, dp));
    }

    // ---- edge fade: these opacities are REMOVED across the band --------------------
    let edge_span = (u.edge.y - u.edge.x) * dp;
    let edge_t = clamp(
        (dist - u.edge.x * dp) / select(edge_span, RN_TINY, abs(edge_span) < RN_TINY),
        0.0,
        1.0,
    );
    let edge_fade = 1.0 - mix(u.edge.z, u.edge.w, edge_t);

    // ---- coverage, and the original's early-out -----------------------------------
    let coverage = rn_aa_step(-dist) * edge_fade * d_body;
    if (coverage < RN_TINY) {
        return src_col;
    }

    // ---- outer rim glint, post-coverage ------------------------------------------
    if (u.light2.z > 0.0) {
        var within = 0.0;
        if (dist <= 2.0) {
            within = 1.0;
        }
        let glint = exp(-abs(dist) / max(u.light2.w * scale * dp, RN_EPS)) * within * d_body;
        rgb += vec3<f32>(glint * u.light2.z / max(coverage, 0.25));
    }

    rgb = rn_apply_edge_line(rgb, dist, u, dp);

    let glass = rn_to_linear3(rgb) * coverage;
    let output_rgb = src_col.rgb + glass * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: Rn26GlassUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
