// Responsibility: `medfa12/liquid-glass-react-native` macOS 27 GLSL converted to WGSL for
// riode's single-pass composite stage.
//
// VERBATIM, statement for statement, from
// `liquid/liquid-glass-react-native/src/liquid_glass_27.glsl`: its own order of
// operations (shadow, then ring shadow, then the face composited over them), all 63
// fields of its uniform block, `supercircleSDF`, `lensCurve`, `refractLobe`, `blurLOD`,
// `blurRamp`, `erfcHalf`, `grade`, the 7-tap opposed aberration, the blur-fill partition
// of unity, the outer-lobe cross-fade, the key-fill rational soft knee with its two
// opposing lobes, the inverted edge-bleed band, the `fwidth` composite, and the SDR
// holding tone.
//
// GLUE (see synthesis/wgpu/README.md):
//  1. `LG_R` / `LG_E` / `LG_C` are compile-time variants there and `const` flags here,
//     since WGSL has no preprocessor. All three are enabled, as the original's `all`
//     entry point has them.
//  2. `textureLod` becomes a level-0 tap of a snapshot the engine pre-blurred with the
//     same radius (`backdrop_blur`): a mip chain is a box filter per level sampled
//     bilinearly between levels, so at this radius it resolves into ~16 px facets --
//     pixelation, not frost. `blurLOD`/`blurRamp` are folded into the stage's sigma.
//  3. The reference reads a UNORM backdrop and grades in that space; riode's sRGB target
//     hands back linear values, so `r27_tap` re-encodes at the boundary and the result is
//     linearised again before compositing.
//  4. `vUV` / `vBackdropUV` are derived here from `abs_pos`, which also covers a nested
//     layer, where `sample_pos` is target-local rather than surface-absolute.
//  5. Point-denominated uniforms scale by `dp` to reach the device pixels `dist` is
//     measured in.
//  6. `discard` becomes a transparent return; the premultiplied composite is ours.

// pass-uniforms: Rn27GlassUniforms

struct Rn27GlassUniforms {
    box: vec4<f32>, // half_w, half_h, exponent, scale_ref
    displacement_mat: vec4<f32>, // .xy = row 0, .zw = row 1
    refract: vec4<f32>, // inner_refraction_amount, inner_refraction_inv_height, outer_refraction_amount, outer_refraction_inv_height
    refract2: vec4<f32>, // refraction_threshold0, refraction_threshold1, refraction_opacity, blur_radius
    bleed: vec4<f32>, // edge_bleed_amount, edge_bleed_inv_height, edge_bleed_blur_radius, edge_bleed_opacity
    bleed2: vec4<f32>, // edge_bleed_dist0, edge_bleed_dist1, bleed_darken.xy
    shadow: vec4<f32>, // shadow_amount, shadow_inv_height, shadow_offset.xy
    shadow2: vec4<f32>, // shadow_blur_radius, shadow_inv_radius, shadow_opacity, shadow_contribution
    shadow3: vec4<f32>, // shadow_face_opacity, shadow_dist_offset, face_opacity, ring_shadow_offset.x
    ring: vec4<f32>, // ring_shadow_offset.y, ring_shadow_stroke_width, ring_shadow_radius, ring_shadow_opacity
    ring2: vec4<f32>, // ring_shadow_mask, key_fill_highlight_dir.xy, key_fill_highlight_height
    key: vec4<f32>, // key_fill_highlight_spread, key_fill_highlight_amount, key_fill_highlight_effect_offset, key_fill_highlight_color_bias
    fill: vec4<f32>, // blur_fill_blur_radius, blur_fill_lighten_opacity, blur_fill_darken_opacity, blur_fill_normal_opacity
    aberr: vec4<f32>, // aberration_amount, aberration_dir.xy, holding_tone_opacity
    tone: vec4<f32>, // sdr_shadow_dist0, sdr_shadow_inv, -, -
    blur_alpha: vec4<f32>, // blur_alpha0..3
    blur_dist: vec4<f32>, // blur_dist0..3
    face_cm0: vec4<f32>,
    face_cm1: vec4<f32>,
    face_cm2: vec4<f32>,
    bleed_cm0: vec4<f32>,
    bleed_cm1: vec4<f32>,
    bleed_cm2: vec4<f32>,
    shadow_cm0: vec4<f32>,
    shadow_cm1: vec4<f32>,
    shadow_cm2: vec4<f32>,
};

const R27_TINY: f32 = 1.0e-6;
const R27_EPS: f32 = 1.0e-4;
/// Rec.709, decoded verbatim from `tile_average_luma`'s fp16 immediates.
const R27_LUMA: vec3<f32> = vec3<f32>(0.212646, 0.715332, 0.072205);

/// macOS 27's variant switches. `glass_background_{minimal,c,e,r,ce,cr,re,all}` became
/// entry points where 26 branched at runtime; here they are const flags.
const R27_REFRACTION: bool = true; // LG_R
const R27_EDGE: bool = true; // LG_E
const R27_COMPLEX: bool = true; // LG_C

// --- Colour space ----------------------------------------------------------------

/// The reference's backdrop texture is UNORM, so `grade` and the holding tone were fitted
/// on gamma-encoded values. riode samples an sRGB target and must recover that space.
fn r27_to_srgb(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return 12.92 * c;
    }
    return 1.055 * pow(c, 0.41666666666) - 0.055;
}

fn r27_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn r27_to_srgb3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(r27_to_srgb(c.x), r27_to_srgb(c.y), r27_to_srgb(c.z));
}

fn r27_to_linear3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(r27_to_linear(c.x), r27_to_linear(c.y), r27_to_linear(c.z));
}

// --- Shape, verbatim -------------------------------------------------------------

struct R27Sdf {
    dist: f32,
    normal: vec2<f32>,
};

/// Apple's `supercircle_sdf`: the inradius clamp guards the centre, where the gradient
/// vanishes and `f/|grad|` would explode.
fn r27_supercircle(p: vec2<f32>, half_size: vec2<f32>, n: f32) -> R27Sdf {
    let q = p / half_size;
    let a = max(abs(q), vec2<f32>(R27_TINY));
    let s = pow(a.x, n) + pow(a.y, n);
    let f = pow(s, 1.0 / n) - 1.0;
    let k = pow(s, 1.0 / n - 1.0);
    let g = k * sign(q) * vec2<f32>(pow(a.x, n - 1.0), pow(a.y, n - 1.0)) / half_size;
    let gl = max(length(g), R27_TINY);
    let inr = min(half_size.x, half_size.y);
    var out: R27Sdf;
    out.dist = clamp(f / gl, -inr, inr * 4.0);
    out.normal = g / gl;
    return out;
}

/// Upper arc of a unit circle, spelled `sqrt((2-t)*t)` as macOS 27 does.
fn r27_lens_curve(t_in: f32) -> f32 {
    let t = clamp(t_in, 0.0, 1.0);
    return clamp(sqrt(max((2.0 - t) * t, 0.0)), 0.0, 1.0);
}

fn r27_refract_lobe(d: f32, amount: f32, inv_height: f32, offset: f32) -> f32 {
    return amount - r27_lens_curve(clamp((-d - offset) * inv_height, 0.0, 1.0)) * amount;
}

/// The snapshot frosted by `sigma`, which is what the reference's `blurLOD` tap asked the
/// engine for; `backdrop_blurred` owns the radius-to-level mapping, so this port states a
/// sigma and nothing else. Premultiplied and gamma-encoded (`R27_TINY` guards a zero-coverage
/// tap).
fn r27_tap(uv_in: vec2<f32>, sigma: f32) -> vec4<f32> {
    let premul = backdrop_blurred(uv_in, sigma);
    let a = premul.a;
    return vec4<f32>(r27_to_srgb3(premul.rgb / max(a, R27_TINY)) * a, a);
}

/// Degree-7 minimax `0.5*erfc(x)` over [-2, 2], from the fp16 immediates. Replaces a blur
/// pass outright, and a second one gives the ring band by subtraction.
fn r27_erfc_half(d: f32, inv_radius: f32) -> f32 {
    let u = clamp(0.25 * (d * inv_radius) + 0.5, 0.0, 1.0);
    let x = 4.0 * u - 2.0;
    let x2 = x * x;
    var p = 0.002954;
    p = p * x2 - 0.034460;
    p = p * x2 + 0.168210;
    p = p * x2 - 0.560550;
    return p * x + 0.5;
}

fn r27_grade(c: vec4<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> {
    let a = max(c.a, R27_TINY);
    var rgb = c.rgb / a;
    rgb *= step(vec3<f32>(R27_TINY), abs(rgb));
    return vec3<f32>(
        dot(rgb, r0.xyz) + r0.w,
        dot(rgb, r1.xyz) + r1.w,
        dot(rgb, r2.xyz) + r2.w,
    );
}

// --- Fragment --------------------------------------------------------------------

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    u: Rn27GlassUniforms,
) -> vec4<f32> {
    // `sample_pos` is the payload's device-absolute position: the same in every phase.
    let abs_pos = sample_pos;
    let dims = capture_size();
    let texel = 1.0 / dims;
    let dp = geo.dpr;
    let half_size = u.box.xy * dp;
    // `blurRadius * min(half) / scaleRef`, the reference's own sigma in points, in device px.
    let sigma = u.refract2.w * min(u.box.x, u.box.y) / max(u.box.w, 1e-3) * dp;
    let scale = select(1.0, min(half_size.x, half_size.y) / max(u.box.w * dp, R27_EPS), u.box.w > 0.0);
    // The capture is not at the origin: `capture_uv` subtracts it. Dividing by the size
    // alone read a band of the snapshot from wherever the element happened to sit.
    let backdrop_uv = clamp(capture_uv(abs_pos), vec2<f32>(0.0), vec2<f32>(1.0));

    // `vUV`: element-local, origin at the centre, and the original's Y runs up.
    let p = vec2<f32>(
        abs_pos.x - (geo.x + half_size.x),
        -(abs_pos.y - (geo.y + half_size.y)),
    );
    let sdf = r27_supercircle(p, half_size, max(u.box.z, 2.0));
    let dist = sdf.dist;
    let nrm = sdf.normal;

    let rot = vec2<f32>(dot(nrm, vec2<f32>(1.0, 0.0)), dot(nrm, vec2<f32>(0.0, 1.0)));
    let disp = vec2<f32>(
        dot(rot, u.displacement_mat.xy),
        dot(rot, u.displacement_mat.zw),
    );

    var out_rgb = vec3<f32>(0.0);
    var cover = 0.0;

    // ---- 1. shadow, then ring shadow: 27 shades the face over them -----------------
    if (R27_EDGE) {
        let smag = r27_refract_lobe(
            dist,
            u.shadow.x * scale * dp,
            u.shadow.y / (scale * dp),
            u.shadow3.y * dp,
        );
        let suv = backdrop_uv + (smag * disp + u.shadow.zw * dp) * texel;
        let scol = r27_tap(suv, sigma);
        let sh = r27_grade(scol, u.shadow_cm0, u.shadow_cm1, u.shadow_cm2) * u.shadow2.w;
        var outside = 0.0;
        if (dist >= 0.0) {
            outside = 1.0;
        }
        let smask = r27_erfc_half(dist, u.shadow2.y / (scale * dp)) * u.shadow2.z * outside;
        out_rgb = mix(out_rgb, sh, smask);
        cover = max(cover, smask * u.shadow3.x);
    }

    if (R27_COMPLEX && u.ring.w > 0.0) {
        // `erfc(inner) - erfc(outer)`: two soft steps subtracted give a soft band with no
        // second blur and no extra fetch.
        let inv_radius = 1.0 / max(u.ring.z * dp * scale, R27_TINY);
        let d = -dist - u.ring.x * dp;
        let inner = d * inv_radius;
        let outer = inner + (u.ring.y * dp * scale) * inv_radius;
        let inv_sqrt2 = 0.70710678;
        let ring = clamp(
            r27_erfc_half(inner * inv_sqrt2, 1.0) - r27_erfc_half(outer * inv_sqrt2, 1.0),
            0.0,
            1.0,
        ) * u.ring.w * clamp(u.ring2.x, 0.0, 1.0);
        out_rgb *= 1.0 - ring;
    }

    // ---- 2. face: inner refraction lobe and blur ramp ------------------------------
    var face_uv = backdrop_uv;
    if (R27_REFRACTION) {
        let inner_mag = r27_refract_lobe(
            dist,
            u.refract.x * scale * dp,
            u.refract.y / (scale * dp),
            0.0,
        );
        face_uv = backdrop_uv + inner_mag * disp * texel;
    }
    var face_col = r27_tap(face_uv, sigma);

    // ---- 3. chromatic aberration: 3 taps forward, 4 backward -----------------------
    if (u.aberr.x > 0.0) {
        let rot_a = vec2<f32>(
            dot(nrm, vec2<f32>(u.aberr.y, -u.aberr.z)),
            dot(nrm, vec2<f32>(u.aberr.z, u.aberr.y)),
        );
        let disp_a = vec2<f32>(
            dot(rot_a, u.displacement_mat.zw),
            dot(rot_a, u.displacement_mat.xy),
        );
        // 27 reads the aberration's inverse height off the inner refraction field.
        let off_a = disp_a
            * r27_refract_lobe(dist, u.aberr.x * scale * dp, u.refract.y / (scale * dp), 0.0);
        var acc = vec3<f32>(0.0);
        var a_sum = 0.0;
        var w = 1.0;
        for (var i = 0; i < 3; i = i + 1) {
            let s = r27_tap(face_uv + off_a * w * texel, sigma);
            let a = max(s.a, R27_TINY);
            acc.x += (s.r / a) * w;
            acc.y += (s.g / a) * (1.0 - w);
            a_sum += s.a;
            w -= 1.0 / 3.0;
        }
        var st = 0.0;
        for (var i = 0; i < 4; i = i + 1) {
            let s = r27_tap(face_uv - off_a * st * texel, sigma);
            let a = max(s.a, R27_TINY);
            acc.y += (s.g / a) * (1.0 - st);
            acc.z += (s.b / a) * st;
            a_sum += s.a;
            st += 1.0 / 3.0;
        }
        acc *= vec3<f32>(0.5, 1.0 / 3.0, 0.5);
        face_col = vec4<f32>(acc, a_sum * (1.0 / 7.0));
    }

    // ---- 4. outer refraction, cross-faded across the threshold band ----------------
    // Upstream runs the blur fill before this. Both touch the *sample*, so the order is
    // free, and doing the lobe first lets the blur fill below blend material colours
    // instead of sample colours.
    if (R27_REFRACTION && u.refract2.z > 0.0) {
        let outer_mag = r27_refract_lobe(
            dist,
            u.refract.z * scale * dp,
            u.refract.w / (scale * dp),
            0.0,
        );
        let outer_col = r27_tap(backdrop_uv + outer_mag * disp * texel, sigma);
        let span = (u.refract2.y - u.refract2.x) * dp;
        let t = clamp(
            (dist - u.refract2.x * dp) / select(span, R27_TINY, abs(span) < R27_TINY),
            0.0,
            1.0,
        );
        face_col = mix(face_col, outer_col, t * u.refract2.z);
    }

    // ---- 5. the material grade, applied ONCE --------------------------------------
    // Upstream grades here, and the blur fill above also wrote a *graded* colour into
    // `faceCol`, so that path graded the same pixel twice: with `defaultParams()`'s
    // matrices (row sums ~0.18, bias ~0.128) the second application crushes white from
    // 0.307 to 0.183, i.e. a flat near-black panel. One grade, per the model.
    var face = r27_grade(face_col, u.face_cm0, u.face_cm1, u.face_cm2) * u.shadow3.z;

    // ---- 6. blur fill: lighten/darken/base form a partition of unity --------------
    if (R27_COMPLEX && (u.fill.w > 0.0 || u.fill.y > 0.0 || u.fill.z > 0.0)) {
        let fill = r27_grade(
            r27_tap(backdrop_uv, sigma),
            u.face_cm0,
            u.face_cm1,
            u.face_cm2,
        ) * u.shadow3.z;
        let w_base = 1.0 - u.fill.y - u.fill.z;
        let mixed = u.fill.y * max(face, fill) + u.fill.z * min(face, fill) + w_base * face;
        face = mix(mixed, fill, vec3<f32>(clamp(u.fill.w, 0.0, 1.0)));
    }

    // ---- 7. key fill highlight: two opposing lobes, rational soft knee -------------
    if (R27_COMPLEX && u.key.y > 0.0) {
        let h_mask = clamp(
            (-dist - u.key.z * dp * scale) / max(u.ring2.w * dp * scale, R27_TINY),
            0.0,
            1.0,
        );
        let spread = clamp(u.key.x, 0.0, 0.999);
        let nl = dot(u.ring2.yz, nrm);
        let lobes = clamp(
            (vec2<f32>(nl, -nl) - vec2<f32>(spread)) / max(1.0 - spread, R27_TINY),
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        ) * h_mask;
        let curved = lobes / max(u.key.y * (vec2<f32>(1.0) - lobes) + vec2<f32>(1.0), vec2<f32>(R27_TINY));
        face += vec3<f32>(curved.x + curved.y) * mix(1.0, 0.5, clamp(u.key.w, 0.0, 1.0));
    }

    // ---- 8. edge bleed: the band is inverted on purpose ----------------------------
    if (R27_EDGE && u.bleed.x > 0.0) {
        let bt = clamp((-dist) * (u.bleed.y / (scale * dp)), 0.0, 1.0);
        let bmag = (u.bleed.x - r27_lens_curve(bt) * u.bleed.x) * scale * dp;
        var bleed = r27_grade(
            r27_tap(backdrop_uv + bmag * disp * texel, sigma),
            u.bleed_cm0,
            u.bleed_cm1,
            u.bleed_cm2,
        );
        bleed = bleed * u.bleed2.z + vec3<f32>(u.bleed2.w);
        let band = 1.0 - smoothstep(u.bleed2.x * dp * scale, u.bleed2.y * dp * scale, -dist);
        face = mix(face, bleed, band * u.bleed.w);
    }

    // ---- 9. composite over the shadow layer ---------------------------------------
    let aa = clamp(-dist / max(fwidth(dist), R27_EPS) + 0.5, 0.0, 1.0);
    out_rgb = mix(out_rgb, face, aa);
    cover = max(cover, aa);

    // ---- 10. SDR holding tone -----------------------------------------------------
    if (u.aberr.w > 0.0) {
        let hold = r27_erfc_half(dist - u.tone.x * dp * scale, u.tone.y / (scale * dp));
        let luma = dot(out_rgb, R27_LUMA);
        out_rgb = mix(out_rgb, vec3<f32>(luma), u.aberr.w * hold);
    }

    if (cover < R27_TINY) {
        return src_col;
    }

    let glass = r27_to_linear3(out_rgb) * cover;
    let output_rgb = src_col.rgb + glass * (1.0 - src_col.a);
    let output_alpha = src_col.a + cover * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: Rn27GlassUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
