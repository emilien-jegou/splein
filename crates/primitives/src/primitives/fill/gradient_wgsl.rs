// Responsibility: The WGSL stages of the fill gradient — one walk per kind.

/// The linear stage: `params` is `(stop count, cos(angle), sin(angle), 0)` and
/// the stop walk runs along the CSS gradient line. Kept byte-compatible with
/// the pre-radial layout, so existing linear gradients keep their uniforms.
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
    let box = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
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

/// The radial stage: `params` is `(stop count, center.x, center.y, radius)` —
/// the center as a fraction of the box, the radius in pixels — and the stop
/// walk runs outward from the center. Same stop table, same walk, same blend
/// as the linear stage; only the mapping from pixel to `t` differs.
pub const RADIAL_GRADIENT_WGSL: &str = r#"
// pass-uniforms: GradientUniforms
struct GradientUniforms {
    params: vec4<f32>,             // x = stop count, y = center.x, z = center.y, w = radius (px)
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

    // The circle, in box space: the center is a fraction of the box, the radius
    // is pixels, and `t` is the pixel's distance from the center over it.
    let box = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
    let center = vec2<f32>(u.params.y, u.params.z) * box;
    let radius = max(u.params.w, 1e-4);
    let t = clamp(distance((*payload).uv * box, center) / radius, 0.0, 1.0);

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
