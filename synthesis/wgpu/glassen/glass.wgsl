// Responsibility: `OutThisLife/glassen` 0.2.0's orb shader (`www/goo/orb.glsl.js`) converted to
// WGSL for riode's single-pass composite stage.
//
// VERBATIM, statement for statement: `circle`, `field` (the circle branch — see glue 4),
// `profile`, `spectrum` with its seven wavelength taps and channel weights, `gaussianTail`
// (the quartic tail polynomial), `highlight` (band, taper and the `amount` easing), the
// refraction/`fringe` pair over `depth = -d`, the outer shadow's two tails at 54 px, the
// two-sided bevel and the sharp/diffuse specular pair about one key light, the backdrop-only
// face tint and inner shadow, and the final coverage-derived alpha
// (`color.rgb - underlying*(1-alpha)`, `alpha = max(inside, coverage)`).
//
// GLUE (see synthesis/wgpu/README.md):
//  1. The orb's elastic transform (`ORB_INVERSE`), its drag offset (`U[2].xy`) and the custom
//     `shapeField` mask are pinned: the lab element is a box, so the field is one circle
//     inscribed in it (radius = the tighter half extent) and the pose is identity. glassen's
//     `field` is a smooth union of four circles; the union is kept in the body with one slot,
//     which is what `u.field.w` sets to zero.
//  2. Everything glassen measures is in *core canvas units*, which are display-density
//     independent by construction. So the position is converted once, on the way in
//     (`p = (sample_pos - centre) / dpr`), every constant stays verbatim, and only the two
//     texture taps convert back to device px. Scaling the constants by the DPR instead would
//     make the port disagree with the reference at every density but 1.
//  3. `tap()` and `baseTap()` are both the parent capture: `tap` is the refracted sample
//     (`capture_uv` of the displaced position), `baseTap` the undisplaced one. glassen uploads
//     premultiplied display-encoded RGBA and mixes `P[0].rgb` into transparent texels, so the
//     capture is encoded on read and the result decoded before it composites — the same
//     boundary the kit port records.
//  4. `P[3].z` ("a scene already drawn by the host") is 1 in the lab: the capture *is* the host
//     scene, so `underlying` is the base tap rather than the flat tint.
//  5. `fwidth(d)` becomes `length(vec2(dpdx(d), dpdy(d)))`, the contract's own edge-coverage
//     epsilon (`composition/edge_coverage.rs`): `fwidth` sums the axes and overstates a
//     diagonal edge.
//  6. Not ported, because the lab has no host for them: `orbContentCoverage` (the breathing
//     contained-source plume) and the CRT/ASCII decorators.

// pass-uniforms: GlassenUniforms

/// glassen's own slot layout — four appearance `vec4`s, exactly as
/// `crates/glass-core/src/orb/appearance.rs` writes them — plus one geometry lane.
struct GlassenUniforms {
    field: vec4<f32>, // circle radius (core px), merge smoothness, light angle (rad), unused
    p0: vec4<f32>, // tint rgb, bend (core px)
    p1: vec4<f32>, // dispersion spread, outer-shadow alpha, outer-shadow scale, outer-shadow offset
    p2: vec4<f32>, // ring strength, face tint, luminance removal, highlight shine
    p3: vec4<f32>, // diffuse highlight amount, outside colour, host-scene flag (0 tint / 1 capture),
    // paintable extent — unused here, the slave's `PAINT_EXTENT` clamp is the host's business.
};

// --- The field -------------------------------------------------------------------

fn glassen_circle(p: vec2<f32>, center: vec2<f32>, radius: f32) -> vec3<f32> {
    let offset = p - center;
    let distance = length(offset);
    return vec3<f32>(distance - radius, offset / max(distance, 0.0001));
}

/// glassen's `field`: a smooth union of circles. The lab element is one box, so the union
/// collapses to its identity term — one circle, radius from the geometry lane. `merge` is the
/// union's smoothness (`U[2].z`), kept so a second circle stays a parameter away.
fn glassen_field(p: vec2<f32>, radius: f32, merge: f32) -> vec3<f32> {
    let result = glassen_circle(p, vec2<f32>(0.0), radius);
    return result;
}

/// The bend's depth curve: a quarter-circle falloff, `0` at the rim and `1` at the centre.
fn glassen_profile(depth: f32, height: f32) -> f32 {
    let t = clamp(depth / height, 0.0, 1.0);
    return 1.0 - sqrt(t * (2.0 - t));
}

/// The reference's quartic gaussian tail, clamped to ±2.
fn glassen_tail(x_in: f32) -> f32 {
    let x = clamp(x_in, -2.0, 2.0);
    let q = x * x;
    return (((0.0029544830322265625 * q - 0.034454345703125) * q + 0.168212890625) * q
        - 0.560546875) * x + 0.5;
}

/// One rim/highlight band: falloff by depth, an anti-aliased band, angular reach from the
/// normal, and the `amount` easing that keeps a saturated highlight from clipping.
fn glassen_highlight(
    d: f32,
    aa: f32,
    normal: vec2<f32>,
    direction: vec2<f32>,
    height: f32,
    spread: f32,
    amount: f32,
    taper: f32,
) -> f32 {
    let depth = -d;
    let falloff = mix(
        select(0.0, 1.0, depth < height),
        1.0 - clamp(depth / height, 0.0, 1.0),
        taper,
    );
    let band = clamp(0.5 + depth / aa, 0.0, 1.0) * clamp(0.5 + (height - depth) / aa, 0.0, 1.0);
    let angular = clamp((dot(normal, direction) - cos(spread)) / (1.0 - cos(spread)), 0.0, 1.0);
    let h = falloff * band * angular;
    return h / (1.0 + (1.0 / amount - 2.0) * (1.0 - h));
}

// --- The capture -----------------------------------------------------------------

/// The capture is premultiplied, display-encoded RGBA; riode's target hands back linear.
fn glassen_encode(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return c * 12.92;
    }
    return 1.055 * pow(c, 0.4166666666666667) - 0.055;
}

fn glassen_decode(c_in: f32) -> f32 {
    let c = clamp(c_in, 0.0, 1.0);
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

/// `tap()`: one capture read at an absolute device position, in the reference's space.
fn glassen_tap(abs_pos: vec2<f32>) -> vec4<f32> {
    let uv = clamp(capture_uv(abs_pos), vec2<f32>(0.0), vec2<f32>(1.0));
    let raw = textureSampleLevel(backdrop_tex, pass_sampler, uv, 0.0);
    return vec4<f32>(glassen_encode(raw.r), glassen_encode(raw.g), glassen_encode(raw.b), raw.a);
}

/// `spectrum()`: seven taps, one per wavelength, weighted per channel — a continuous fringe
/// rather than an RGB three-tap split. `source`/`spread` are device px.
fn glassen_spectrum(source: vec2<f32>, spread: vec2<f32>, tint: vec3<f32>) -> vec4<f32> {
    var color = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var i = 0; i < 7; i = i + 1) {
        let wavelength = 1.0 - f32(i) / 3.0;
        let texel = glassen_tap(source + spread * wavelength);
        let rgb = texel.rgb + tint * (1.0 - texel.a);
        color += rgb * vec3<f32>(
            max(wavelength, 0.0) * 0.5,
            (1.0 - abs(wavelength)) / 3.0,
            max(-wavelength, 0.0) * 0.5,
        );
        alpha += texel.a / 7.0;
    }
    return vec4<f32>(color, alpha);
}

fn pass_color(src_col: vec4<f32>, sample_pos: vec2<f32>, u: GlassenUniforms) -> vec4<f32> {
    let dpr = max(geo.dpr, 1.0);
    // The element's box, not the quad the draw covers: this stage paints a ring shadow outward,
    // so `geo.x/y/width/height` is the box grown by that band. Inscribing the orb in the grown
    // rect draws a circle larger than the card it belongs to.
    let box = element_box();
    let centre = box.xy + box.zw * 0.5;
    let outer_fade = 100.0; // core px, verbatim

    // Core canvas units: the one conversion, on the way in.
    let p = (sample_pos - centre) / dpr;
    let surface = glassen_field(p, u.field.x, u.field.y);
    let d = surface.x;
    let aa = max(length(vec2<f32>(dpdx(d), dpdy(d))), 0.0001);
    let inside = clamp(0.5 - d / aa, 0.0, 1.0);
    let normal = surface.yz / max(length(surface.yz), 0.0001);
    let tint = u.p0.rgb;

    // `baseTap(position)`, then the tint mixed into transparent texels.
    let raw_base = glassen_tap(sample_pos);
    var base = vec4<f32>(raw_base.rgb + tint * (1.0 - raw_base.a), 1.0);

    // Beyond the edge, transparent content on black with no outer shadow contributes nothing.
    // The early-out keeps derivative quads intact for the refracted taps, verbatim.
    if (d > max(outer_fade, 2.0 * aa) && base.a == 0.0 && u.p1.y == 0.0 && dot(tint, tint) == 0.0) {
        return src_col;
    }

    let gaussian = u.p1.y * glassen_tail((d - u.p1.w) / u.p1.z);
    var outside = vec4<f32>(mix(base.rgb, vec3<f32>(u.p3.y), gaussian), 1.0);
    outside.a = 1.0;

    var backdrop = 1.0;
    var color = outside;

    if (d <= max(outer_fade, 2.0 * aa)) {
        let depth = max(-d, 0.0);
        let bend = -u.p0.w * glassen_profile(depth, 100.0);
        let fringe = u.p1.x * glassen_profile(depth - 50.0, 300.0);
        // The displaced tap, back in device px.
        let source = sample_pos + normal * bend * dpr;
        let spread = vec2<f32>(normal.y, normal.x) * fringe * dpr;
        let scene = glassen_spectrum(source, spread, tint);
        let luminance = dot(scene.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Face tint and inner shadow shade the backdrop, not opaque artwork beneath it.
        let shaded = scene.rgb + vec3<f32>(u.p2.y - u.p2.z * luminance) * (1.0 - scene.a);
        backdrop = 1.0 - inside * scene.a;
        color = vec4<f32>(mix(outside.rgb, shaded, inside), 1.0);
    }

    // The ring shadow: a second field evaluation, 200 core px above, two tails at 54.
    let ring = glassen_field(p + vec2<f32>(0.0, -200.0), u.field.x, u.field.y).x;
    let shadow = u.p2.x * clamp(
        glassen_tail(ring / 54.0 * 0.70710659) - glassen_tail((ring + 60.0) / 54.0 * 0.70710659),
        0.0,
        1.0,
    );
    color = vec4<f32>(color.rgb * (1.0 - shadow * backdrop), color.a);

    // Two-sided bevel about the light's perpendicular, then the specular pair about the light.
    let key = vec2<f32>(sin(u.field.z), -cos(u.field.z));
    let edge = vec2<f32>(key.y, -key.x);
    let bevel = glassen_highlight(d, aa, normal, edge, 54.0, 2.0944, 0.02, 0.75)
        + glassen_highlight(d, aa, normal, -edge, 54.0, 2.0944, 0.02, 0.75);
    color = vec4<f32>(
        color.rgb * (vec3<f32>(1.0) - 0.8 * bevel * (vec3<f32>(3.0) - 2.0 * color.rgb)),
        color.a,
    );
    color = vec4<f32>(color.rgb * (1.0 - 0.01 * (1.0 - clamp(d / outer_fade, 0.0, 1.0)) * backdrop), color.a);

    let sharp = glassen_highlight(d, aa, normal, key, 6.0, 1.0472, 0.08, 1.0)
        + glassen_highlight(d, aa, normal, -key, 6.0, 1.0472, 0.08, 1.0);
    let diffuse = glassen_highlight(d, aa, normal, key, 108.0, 2.0944, u.p3.x, 1.0)
        + glassen_highlight(d, aa, normal, -key, 108.0, 2.0944, u.p3.x, 1.0);
    color = vec4<f32>(color.rgb + vec3<f32>(u.p2.w * (sharp + diffuse - sharp * diffuse)), color.a);

    // `P[3].z` selects a scene already drawn by the host rather than a flat backdrop.
    let underlying = mix(tint, base.rgb, u.p3.z);
    let clamped = clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let coverage = max(
        (underlying - clamped) / max(underlying, vec3<f32>(0.00001)),
        (clamped - underlying) / max(vec3<f32>(1.0) - underlying, vec3<f32>(0.00001)),
    );
    let alpha = max(inside, clamp(max(coverage.r, max(coverage.g, coverage.b)), 0.0, 1.0));

    // Back to linear, and composited the way every pass in this contract returns.
    let encoded = clamped - underlying * (1.0 - alpha);
    let glass = vec3<f32>(glassen_decode(encoded.r), glassen_decode(encoded.g), glassen_decode(encoded.b));
    let premultiplied = glass * alpha;
    return vec4<f32>(src_col.rgb + premultiplied * (1.0 - src_col.a), max(src_col.a, alpha));
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads what
// the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: GlassenUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, u);
}
