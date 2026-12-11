// pass-uniforms: VerbatimGlassUniforms
// Responsibility: One exponential-decay lens over one sharp backdrop sample, transcribed
// from `shaders/glass/{shape,refract}.wgsl`.
//
// This backend exists to show one implementation's refraction and nothing else: no
// blur, no tint, no saturation, no tone curve, no wash, no rim. The lens is the
// reference's own, coefficient for coefficient:
//
//     v      = (e^(-d/decay) - e^(-band/decay)) / (1 - e^(-band/decay))
//     amount = lens_strength * band * v - lens_edge * e^(-d/edge_decay)
//     sample = p + n * amount
//
// with `d` the distance inside the outline. `v` is exactly 0 at `d = band`, so the
// warp ends at the band instead of being clamped there; the second term is the
// hard edge pull that puts the outermost pixel's displacement at `-lens_edge`
// even where the first term is still rising. The normal comes from a wider-radius
// copy of the same field (`normal_radius_scale`), which is what keeps it turning
// smoothly through the corner rather than kinking where the arc meets the run.
//
// `refraction` scales the whole displacement, so 0 is flat; every other handle is
// inert here — the reference's dispersion, frost and bevel live in stages this
// backend deliberately does not carry.

struct VerbatimGlassUniforms {
    optics: vec4<f32>, // band px, decay px, lens strength, refraction 0..1
    edge: vec4<f32>, // rim pull px, its decay px, corner radius px, normal radius scale
};

/// `sdSuperellipseBox`, verbatim, coefficient for coefficient.
///
/// The interior term is the unsmoothed `max` of the two signed axis distances, so an
/// unrounded corner stays unrounded: its contours meet at a right angle instead of
/// turning through an arc. Nothing here smooths it.
fn vb_sd_superellipse_box(p: vec2<f32>, half_size: vec2<f32>, r0: f32, n: f32) -> f32 {
    let r = min(r0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + r;
    let m = max(q, vec2<f32>(0.0));
    let corner = pow(pow(m.x, n) + pow(m.y, n), 1.0 / n);
    return corner + min(max(q.x, q.y), 0.0) - r;
}

/// `shapeOf`, verbatim: the field at a point, at `radius_scale` times the shape's own
/// radius. The scale is the reference's `normal_radius_scale`: it turns the normal
/// gently where an arc meets a run, and is a no-op on an unrounded corner.
fn vb_shape(
    p: vec2<f32>,
    half_size: vec2<f32>,
    radius: f32,
    n: f32,
    radius_scale: f32,
) -> f32 {
    return vb_sd_superellipse_box(p - half_size, half_size, radius * radius_scale, n);
}

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    u: VerbatimGlassUniforms,
) -> vec4<f32> {
    let half_size = vec2<f32>(geo.content_width, geo.content_height) * 0.5;
    // The box's own space: the box starts at its own corner, not at the grown quad's.
    let local = sample_pos - element_box().xy;
    let k = geo.dpr;
    let radius = u.edge.z * k;
    let band = u.optics.x * k;
    let decay = max(u.optics.y * k, 1e-3);
    let edge = u.edge.x * k;
    let edge_decay = max(u.edge.y * k, 1e-3);

    // The depth is the exact field, the same distance the coverage is measured from.
    let d = vb_shape(local, half_size, radius, 2.0, 1.0);
    let coverage = sdf_coverage(d);
    if (coverage <= 0.0) {
        return src_col;
    }

    // The outward unit normal from the widened field at +-1 px, the reference's own
    // `normal_radius_scale`.
    let scale = u.edge.w;
    let fxp = vb_shape(local + vec2<f32>(1.0, 0.0), half_size, radius, 2.0, scale);
    let fxm = vb_shape(local - vec2<f32>(1.0, 0.0), half_size, radius, 2.0, scale);
    let fyp = vb_shape(local + vec2<f32>(0.0, 1.0), half_size, radius, 2.0, scale);
    let fym = vb_shape(local - vec2<f32>(0.0, 1.0), half_size, radius, 2.0, scale);
    let grad = vec2<f32>(fxp - fxm, fyp - fym) + vec2<f32>(1e-6);
    let normal = grad / length(grad);

    // The lens: a smooth exponential cutoff at `band`, plus the hard edge pull.
    let depth = -d;
    let cut = exp(-band / decay);
    let ex = exp(-max(depth, 0.0) / decay);
    let v = max(ex - cut, 0.0) / max(1.0 - cut, 1e-6);
    var amount = u.optics.z * band * v;
    amount -= edge * exp(-max(depth, 0.0) / edge_decay);
    let point = sample_pos + normal * amount * u.optics.w;

    // One sharp sample of what is behind, and nothing added to it: this backend has no
    // diffusive stage, so it asks the engine for zero radius rather than for a level.
    let sampled = backdrop_blurred(capture_uv(point), 0.0);
    let glass = sampled.rgb / max(sampled.a, 0.004) * coverage;
    let output_rgb = src_col.rgb + glass * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: VerbatimGlassUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
