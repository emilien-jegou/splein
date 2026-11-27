// pass-uniforms: GlassUniforms
// Responsibility: The baseline glass: a superellipse bevel whose slope refracts through
// Snell, under a bevel-lit surface whose rim follows the reference construction.

struct GlassUniforms {
    controls_a: vec4<f32>, // angle degrees, light, refraction, depth
    controls_b: vec4<f32>, // dispersion, frost, splay, shape exponent
    radii: vec4<f32>,      // tl, tr, br, bl in logical px
    gauge: vec4<f32>,      // peak displacement, logical px
};

// The surface's constants, at the values the reference's material was fitted on.
// They are display-referred: the whole lighting block runs on encoded values, so a
// gain of 0.27 means what it means there. Applied to linear values instead, the
// same numbers are several times brighter — which is why the rim read as a stroke.
const BEVEL: f32 = 1.5; // dp, the lit chamfer's width
/// The measured resting rim's gain (bevel 1.6 dp, specular 0.27).
const SPECULAR: f32 = 0.27;
const EDGE_LIGHT: f32 = 1.0; // relative to `SPECULAR`
const FRESNEL: f32 = 0.10;
/// The faint dark line inside the chamfer that reads as thickness.
const INNER_SHADOW: f32 = 0.04;
/// The unlit side's share of the stroke. The rim dims on the shade; it never goes out.
const RIM_UNLIT: f32 = 0.55;
/// The share of the stroke a *lit* edge keeps where it meets the next corner. The
/// shaded edges descend to zero there, so this is what decides whether a vertex reads
/// as a highlight or as a notch.
const LIT_CORNER: f32 = 0.35;
/// The broad directional sheen's strength: light *added* on the lit side and taken
/// away on the opposite one, so the face is a two-fold gradient rather than a glow.
/// It is a wash over the face, not a second light: it has to stay well under the
/// backdrop's own contrast or the sheet reads as painted.
///
/// The share of the face each lobe reaches, from its own edge. It is measured along
/// the light's axis only, so the lobes are straight-sided bands and never trace the
/// outline.
const SHEEN: f32 = 0.03;
const SHEEN_SPREAD: f32 = 0.2;
/// `dispersion`'s top of range as a spread of the *index of refraction*, which is where
/// dispersion physically lives: at 100 the channels refract through 1.5 ± 0.15 instead
/// of through one index three times. The fringe is then a consequence of the same Snell
/// evaluation that makes the lens — it appears only where the surface bends, it grows
/// with the bend, and it costs no second scale factor.
const DISPERSION_SPAN: f32 = 0.15;
/// The widest sample footprint the antialiasing taps are spread over, device px.
///
/// A compromise, not a limit of the mathematics: across the band the displacement moves
/// 5-6 px per pixel, and on the outermost pixel or two — where the profile turns over its
/// peak inside `PEAK_DEPTH` — it moves tens. Three taps cannot integrate that, so they are
/// spread as far as this and no further; what they cannot cover the eye reads as a
/// slightly soft rim rather than as stair-steps.
const FOOTPRINT_CAP: f32 = 6.0;
/// The radius multiple the *direction* is read at: the wider field turns the normal
/// smoothly through a corner instead of kinking where the arc meets the run.
const NORMAL_WIDEN: f32 = 1.55;
/// The index the bevel's slope refracts through. It shapes the falloff: the
/// displacement is normalised by the profile's peak, so it sets no magnitude.
const IOR: f32 = 1.5;
/// The bevel's profile power: 2 is a circular arc, 4 the squircle-matched
/// superellipse. Fixed at the reference's default; `splay` no longer drives it.
const BEVEL_POWER: f32 = 2.0;
/// How far inside the outline the displacement reaches its peak, logical px. The
/// profile is normalised here, so `gauge.x` is the peak and not a rim value.
const PEAK_DEPTH: f32 = 1.5;


/// The field at `p` for a shape of corner radius `radius`.
///
/// Inside, the distance is the distance to the *nearer* edge — `min` of the two
/// signed axis distances — and its iso-contours are therefore **sharp**: the interior
/// offset of a 90° corner is the meeting point of the two offset edges, a right angle,
/// not an arc. That is a property of the field and it is what a corner has to look
/// like, so nothing here smooths it. A smoothed `max` is exactly the mistake that was
/// made twice: it rounds the interior contours themselves, so a square shape carries a
/// rounded one inside it, in the depth *and* in the direction taken from it.
fn glass_field(p: vec2<f32>, half_size: vec2<f32>, radius: f32, n: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius);
    let outside = max(q, vec2<f32>(0.0));
    let curved = pow(pow(outside.x, n) + pow(outside.y, n), 1.0 / n);
    return curved + min(max(q.x, q.y), 0.0) - radius;
}

/// This corner's radius, in device px.
fn glass_corner_radius(local: vec2<f32>, geo: ElementGeo, uniforms: GlassUniforms) -> f32 {
    let half_size = vec2<f32>(geo.width, geo.height) * 0.5;
    var radius = uniforms.radii.x;
    if (local.x > 0.0 && local.y < 0.0) {
        radius = uniforms.radii.y;
    } else if (local.x > 0.0 && local.y > 0.0) {
        radius = uniforms.radii.z;
    } else if (local.x <= 0.0 && local.y > 0.0) {
        radius = uniforms.radii.w;
    }
    return clamp(radius * geo.dpr, 0.0, min(half_size.x, half_size.y));
}

/// The superellipse exponent `geo` asks for: 0 means circular corners.
fn glass_exponent(uniforms: GlassUniforms) -> f32 {
    // `geo` carries resolved radii but not the authored superellipse exponent; that
    // value is packed into controls_b.w by write_uniforms.
    return select(2.0, max(uniforms.controls_b.w, 1.0), uniforms.controls_b.w > 0.0);
}

/// The field at `local`, at `radius_scale` times this corner's radius.
fn glass_field_at(
    local: vec2<f32>,
    geo: ElementGeo,
    uniforms: GlassUniforms,
    radius_scale: f32,
) -> f32 {
    let half_size = vec2<f32>(geo.width, geo.height) * 0.5;
    let radius = clamp(
        glass_corner_radius(local, geo, uniforms) * radius_scale,
        0.0,
        min(half_size.x, half_size.y),
    );
    return glass_field(local, half_size, radius, glass_exponent(uniforms));
}

/// The silhouette: the exact field, so an authored sharp corner stays sharp and its
/// coverage stays one pixel wide.
fn glass_distance(local: vec2<f32>, geo: ElementGeo, uniforms: GlassUniforms) -> f32 {
    return glass_field_at(local, geo, uniforms, 1.0);
}

/// A unit vector, or a fixed direction where the gradient has none to give.
fn normalize_checked(v: vec2<f32>) -> vec2<f32> {
    let len = length(v);
    return select(vec2<f32>(0.0, 1.0), v / len, len > 1e-5);
}

/// The outward normal, from the field at +-1 px, at the reference's own
/// `normal_radius_scale`.
///
/// The widening is the reference's trick and applies to *rounded* corners only: a
/// gentler curvature turns the direction smoothly where an arc meets a straight run.
/// On an unrounded corner it is a no-op (`0 * 1.55` is still `0`), so the normal is
/// the silhouette's own: piecewise constant, flipping between the two edges at the
/// bisector, which is what keeps the corner a corner.
fn glass_normal(local: vec2<f32>, geo: ElementGeo, uniforms: GlassUniforms) -> vec2<f32> {
    let dx = glass_field_at(local + vec2<f32>(1.0, 0.0), geo, uniforms, NORMAL_WIDEN)
        - glass_field_at(local - vec2<f32>(1.0, 0.0), geo, uniforms, NORMAL_WIDEN);
    let dy = glass_field_at(local + vec2<f32>(0.0, 1.0), geo, uniforms, NORMAL_WIDEN)
        - glass_field_at(local - vec2<f32>(0.0, 1.0), geo, uniforms, NORMAL_WIDEN);
    return normalize_checked(vec2<f32>(dx, dy));
}

/// The bevel height profile `h(e) = T (1 - (1-e)^p)^(1/p)`, differentiated: p = 2
/// is a circular arc, p = 4 the squircle-matched profile. The slope is zero at the
/// band's inner edge and diverges at the rim, so `e` is clamped a hair inside both.
fn glass_bevel_slope(e: f32, p: f32) -> f32 {
    let u = 1.0 - clamp(e, 0.002, 0.998);
    let up = pow(u, p);
    return pow(u, p - 1.0) / pow(max(1.0 - up, 1e-4), 1.0 - 1.0 / p);
}

/// Exact Snell deviation for a surface of the given slope, returned as
/// `tan(theta_i - theta_t)` via the tangent difference identity: no transcendental
/// in it, and self-bounding — as the slope goes vertical this tends to
/// `sqrt(n^2 - 1)`, so the small-angle form and its ad-hoc clamp are not needed.
fn glass_snell_shift(slope: f32, ior: f32) -> f32 {
    let inv = inverseSqrt(1.0 + slope * slope);
    let si = slope * inv;
    let ci = inv;
    let st = si / max(ior, 1.0001);
    let ct = sqrt(max(1.0 - st * st, 0.0));
    return (si * ct - ci * st) / max(ci * ct + si * st, 1e-4);
}

/// The displacement `refraction` asks for at `inside`, in device px, refracting through
/// `ior`.
///
/// It is a function rather than an inline expression because the antialiasing needs the
/// *derivative* of exactly this curve, and the three channels need it at three indices:
/// one definition keeps all four consistent.
fn glass_shift(inside: f32, band: f32, peak_shift: f32, peak_px: f32, ior: f32) -> f32 {
    let e = clamp(inside / band, 0.0, 1.0);
    let bend = glass_snell_shift(glass_bevel_slope(e, BEVEL_POWER), ior) * (1.0 - e);
    return bend / max(peak_shift, 1e-4) * peak_px;
}

fn glass_backdrop_at(position: vec2<f32>) -> vec4<f32> {
    let uv = clamp(capture_uv(position), vec2<f32>(0.0), vec2<f32>(1.0));
    let sampled = textureSampleLevel(backdrop_tex, pass_sampler, uv, 0.0);
    // 1e-5, not 1/255: the intermediates are Rgba16Float, so alpha below one 8-bit step is
    // genuine -- and dividing by a larger floor than the true alpha darkens the haze outside
    // a blurred silhouette into a fringe.
    let alpha = max(sampled.a, 1e-5);
    return vec4<f32>(sampled.rgb / alpha, sampled.a);
}

/// One tap of the capture pyramid at `lod`, unpremultiplied.
///
/// 1e-5, not 1/255: the intermediates are Rgba16Float, so alpha below one 8-bit step is
/// genuine -- and dividing by a larger floor than the true alpha darkens the haze outside a
/// blurred silhouette into a fringe.
fn glass_pyramid_at(position: vec2<f32>, lod: f32) -> vec4<f32> {
    let uv = clamp(capture_uv(position), vec2<f32>(0.0), vec2<f32>(1.0));
    let sampled = textureSampleLevel(backdrop_tex, pass_sampler, uv, lod);
    let alpha = max(sampled.a, 1e-5);
    return vec4<f32>(sampled.rgb / alpha, sampled.a);
}

/// The backdrop at `position`, frosted by `sigma` device px.
///
/// Flutter's `ImageFilter.blur` is the upstream reference, and it is a Gaussian of that sigma.
/// The capture's chain states a radius per level (`blur_lod`), and each level is band-limited
/// to its own grid, so one tap of the right level *is* that Gaussian rather than a reading of
/// a coarser image.
///
/// A radius under the first level is the one case the chain cannot state: level 1 already
/// carries `CAPTURE_SIGMA` device px, and interpolating from it toward the sharp level 0 is a
/// mix of a sharp image and a blurred one -- a ghost, not a smaller blur. Those radii are
/// resolved with four taps at the requested sigma over the sharp level instead, which is the
/// same Gaussian the chain would have delivered had it a level that fine.
///
/// This is the shape the frost had before the chain existed (a real-space kernel over the
/// blur radius) and the shape it has above the first level (one tap); what it is *not* is a
/// fixed five-tap binomial whose span had nothing to do with the radius asked for.
fn glass_blur_at(position: vec2<f32>, sigma: f32) -> vec4<f32> {
    if (sigma < 0.5) {
        return glass_backdrop_at(position);
    }
    let lod = blur_lod(sigma);
    if (lod >= 1.0) {
        return glass_pyramid_at(position, lod);
    }
    // Four taps on the corners of a square whose half-diagonal is the sigma itself: the mean
    // is the centre and the variance is `sigma^2` per axis, so the cluster is a Gaussian of
    // this radius as far as the panel can show.
    let offset = sigma / capture_size();
    let uv = capture_uv(position);
    var sum = textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv + offset, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv + vec2<f32>(-offset.x, offset.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv + vec2<f32>(offset.x, -offset.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv - offset, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    let sampled = sum * 0.25;
    let alpha = max(sampled.a, 1e-5);
    return vec4<f32>(sampled.rgb / alpha, sampled.a);
}

/// The backdrop at `position`, smeared along `along` when the displacement is big
/// enough to resample distant content.
///
/// A 30 px displacement maps each pixel to a point a long way away, and an 8-bit
/// backdrop sampled once reads as stair-steps along every edge in it — the "not
/// smooth" look a blur would hide. Three taps along the normal, spread by a
/// fraction of the displacement, restore the low-pass the optics imply.
fn glass_smear_at(position: vec2<f32>, sigma: f32, along: vec2<f32>) -> vec4<f32> {
    if (length(along) < 0.5) {
        return glass_blur_at(position, sigma);
    }
    let centre = glass_blur_at(position, sigma) * 2.0;
    let sides = glass_blur_at(position + along, sigma) + glass_blur_at(position - along, sigma);
    return (centre + sides) * 0.25;
}

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    uniforms: GlassUniforms,
) -> vec4<f32> {
    let half_size = vec2<f32>(geo.width, geo.height) * 0.5;
    let local = sample_pos - (vec2<f32>(geo.x, geo.y) + half_size);
    let d = glass_distance(local, geo, uniforms);
    // One pixel of coverage, as the reference covers its outermost pixel fully.
    let coverage = 1.0 - smoothstep(-0.5, 0.5, d);
    if (coverage <= 0.0) {
        return src_col;
    }

    let dp = geo.dpr;
    let band = max(
        min(max(uniforms.controls_a.w, 0.0) * dp, min(half_size.x, half_size.y)),
        dp,
    );
    // One depth, one direction, one shape: the exact field. Both the displacement and
    // the light read the silhouette's own normal, so a corner is a corner — the two
    // edges keep their own normals right up to the bisector, where they meet. Every
    // attempt to have a corner turn smoothly did it by smoothing a distance, and a
    // smoothed distance is a different shape: its contours round off and the corner
    // reads as a radius the element never had.
    let inside = max(-d, 0.0);
    let bevel = BEVEL * dp;
    let normal = glass_normal(local, geo, uniforms);

    // Refraction: the Snell deviation of the bevel profile's slope, normalised by the
    // value it reaches just inside the outline, so `gauge.x` is literally the peak
    // displacement.
    //
    // Two things used to hollow the rim, and both are gone. The 1.5 px guard existed
    // because the first port sampled *outward* and had to stay inside coverage; this one
    // samples inward, so the guard protected nothing and simply deleted the outermost
    // pixel's displacement — the lip. And the shift was clipped to its peak everywhere
    // inside `PEAK_DEPTH`, which replaced the lip's falloff with a flat cap a pixel or
    // two wide. It is not clipped now: the deviation is bounded on its own (it tends to
    // `sqrt(n² - 1)` as the slope goes vertical), and what the overshoot costs is taken
    // back from the *transmitted* colour by the Fresnel term below, which is where that
    // energy actually goes.
    //
    // The profile is tapered by `(1 - e)`: the Snell deviation of a superellipse slope is
    // a plateau, holding a quarter of its peak across half the band, where the verbatim
    // reference's lip has fallen to a sixth of it by then. The taper matches that decay
    // without touching the peak.
    let e = clamp(inside / band, 0.0, 1.0);
    let slope = glass_bevel_slope(e, BEVEL_POWER);
    // Fresnel from that slope. Inside the chamfer the surface is at grazing incidence and
    // reflects most of what reaches it, so this is what is *not* transmitted; the rim's
    // own Schlick lobe then hands the same energy back as light.
    let cos_i = inverseSqrt(1.0 + slope * slope);
    let f0 = (IOR - 1.0) / (IOR + 1.0);
    let fresnel = f0 * f0 + (1.0 - f0 * f0) * pow(max(1.0 - cos_i, 0.0), 5.0);

    let peak_e = clamp(PEAK_DEPTH * dp / band, 0.0, 1.0);
    let peak_shift = glass_snell_shift(glass_bevel_slope(peak_e, BEVEL_POWER), IOR)
        * (1.0 - peak_e);
    let peak_px = uniforms.gauge.x * dp;

    // Dispersion, as three indices rather than one presented three times: green is the
    // authored index and the normaliser, so `gauge.x` stays the green peak and the fringe
    // falls out of the same Snell evaluation that makes the lens. Blue bends most and red
    // least, which is what a prism does.
    let spread = uniforms.controls_b.x * DISPERSION_SPAN;
    let shift = glass_shift(inside, band, peak_shift, peak_px, IOR);
    let shift_red = glass_shift(inside, band, peak_shift, peak_px, max(IOR - spread, 1.005));
    let shift_blue = glass_shift(inside, band, peak_shift, peak_px, IOR + spread);

    // Splay. The tangential displacement is the point's distance along the edge
    // from that edge's own midpoint, so it vanishes at the middle and grows toward
    // the corners, and the two halves of any centred feature are carried outward
    // away from each other. Sampling toward the midpoint is what stretches them;
    // the fade with the band keeps the field continuous where it meets the flat
    // interior, and the sign is fixed by the tangent, so no edge needs a branch.
    let tangent = vec2<f32>(-normal.y, normal.x);
    let lateral = dot(local, tangent);
    let band_weight = 1.0 - smoothstep(0.0, 1.0, e);
    let splay = -tangent * lateral * (uniforms.controls_b.z * uniforms.gauge.y * band_weight);
    let offset = -normal * shift + splay;
    let offset_red = -normal * shift_red + splay;
    let offset_blue = -normal * shift_blue + splay;

    // How much backdrop one pixel covers. `inside` is a distance, so its gradient is
    // exactly 1 and the sample's motion across one pixel is the derivative of the
    // displacement itself: zero in the flat interior, largest on the outermost pixels
    // where the profile turns over its peak inside `PEAK_DEPTH`. Taps spread over that
    // span are the low-pass the warp implies. A fixed fraction of the shift — what this
    // used to be — is too wide in the interior and too narrow exactly where the rim is
    // steepest.
    let footprint = min(
        0.5 * abs(
            glass_shift(inside + 1.0, band, peak_shift, peak_px, IOR)
                - glass_shift(max(inside - 1.0, 0.0), band, peak_shift, peak_px, IOR)
        ),
        FOOTPRINT_CAP,
    );
    let smear = normal * footprint * 0.5;

    // The frost, uniform over the whole face, rim included.
    //
    // `RenderGlass` preblurs the entire cached crop with `ImageFilter.blur` at
    // `frost * 0.35` logical px (`frostScale` in its calibration) and hands *that* image to
    // every sample, so the reference has no position-dependent blur anywhere: the same
    // radius at the silhouette as in the middle. Anything else is a gradient of blur radii
    // across one panel, which is visible as a seam where the level changes -- and it bought
    // nothing once the frost became one pyramid tap instead of a 25-tap kernel that had to
    // be kept away from the refraction's.
    let frost_sigma = uniforms.controls_b.y * 0.35 * dp;
    // What gets through the surface: everything the Fresnel term does not reflect. Applied
    // to the samples, in linear light, where an attenuation belongs.
    let transmitted = 1.0 - fresnel;
    let red = glass_smear_at(sample_pos + offset_red, frost_sigma, smear).r * transmitted;
    let green = glass_smear_at(sample_pos + offset, frost_sigma, smear).g * transmitted;
    let blue = glass_smear_at(sample_pos + offset_blue, frost_sigma, smear).b * transmitted;

    // Surface light, on encoded values: the constants above were fitted in that
    // space, and the round trip is the identity wherever nothing is added.
    var col = pow(max(vec3<f32>(red, green, blue), vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));

    // The broad sheen, in two folds: light where the light comes from, shadow where it
    // leaves. Both read one thing only — the position across the face projected on the
    // light direction — and nothing of the shape. A wash keyed to the distance from the
    // edge follows the outline: it brightens every rim equally whatever the light does,
    // which is a glow, not a sheen. This one is a plane tilted under a lamp: it has an
    // axis, it spans the whole face, and its contour is a straight line at right angles
    // to the light, not a copy of the border.
    //
    // Both folds are *opacity*: a wash of white on the lit side and of black on the
    // opposite one, at `SHEEN` and only `SHEEN`. Adding a value instead multiplies the
    // effect by the backdrop — 0.06 added to a mid-tone is a 26 % lift in linear light,
    // which is why the same number read as far stronger than it says.
    //
    // Each lobe reaches `SHEEN_SPREAD` of the way across the face and no further: it is
    // the light catching the shoulder of the sheet, not a gradient over its whole
    // surface, and past that shoulder the face is the backdrop's own.
    let angle = uniforms.controls_a.x * 0.017453292519943295;
    let light_dir = vec2<f32>(sin(angle), -cos(angle));
    let light_peak = clamp(uniforms.controls_a.y, 0.0, 1.0);
    let reach = max(dot(abs(light_dir), half_size), 1.0);
    let t = clamp(0.5 - dot(local, light_dir) / (2.0 * reach), 0.0, 1.0);
    let sheen_lit = 1.0 - smoothstep(0.0, SHEEN_SPREAD, t);
    let sheen_shade = smoothstep(1.0 - SHEEN_SPREAD, 1.0, t);
    let wash = SHEEN * light_peak * (sheen_lit - sheen_shade);
    col += (vec3<f32>(1.0) - col) * max(wash, 0.0) - col * max(-wash, 0.0);

    // The rim, in the reference's construction: a chamfer ramp `BEVEL` wide and
    // brightest on the outline, a key lobe on the lit hemisphere and a weaker
    // counter lobe opposite, an outermost edge line weighted by the same facing,
    // Schlick reflectance inside the chamfer, and a faint dark line just inside it
    // that reads as thickness. The light is *added* to the samples rather than
    // mixed toward white, so the rim keeps the colour of what it sits on.
    let bevel_band = 1.0 - smoothstep(0.0, bevel, inside);
    let edge = 1.0 - smoothstep(0.0, bevel * 1.4, inside);
    let inner_line = max((1.0 - smoothstep(0.0, bevel * 2.2, inside)) - bevel_band, 0.0);
    col -= vec3<f32>(inner_line * INNER_SHADOW);

    // The stroke runs the whole outline and descends on a quad-out curve as it reaches
    // the *next* corner: full at the edge's midpoint, easing to nothing at the vertex,
    // so two strokes never double up there. `u` is the position along this edge from
    // its own midpoint, so the descent is per edge and needs no branch on the outline's
    // winding order.
    //
    // It is angle dependent: the lit edges keep `LIT_CORNER` of the stroke at the
    // vertex, the shaded ones descend to nothing. A corner that dims the same amount
    // on both sides is a notch; a corner where the lit stroke crosses one that has
    // already faded is a highlight, which is what a chamfer with a light on it does.
    //
    // The two coordinates are blended by the normal rather than selected by it: on a
    // straight run one of the normal's components is zero and the blend picks that
    // edge's own position, and around a rounded corner it hands over continuously, so
    // the descent never steps where the arc meets the run.
    let axis = abs(normal);
    let ux = abs(local.x) / max(half_size.x, 1.0);
    let uy = abs(local.y) / max(half_size.y, 1.0);
    let u = clamp(
        (axis.y * ux + axis.x * uy) / max(axis.x + axis.y, 1e-4),
        0.0,
        1.0,
    );
    let facing_light = 0.5 + 0.5 * dot(normal, light_dir);
    let quad_out = (1.0 - u) * (1.0 - u);
    let descent = mix(quad_out, 1.0, LIT_CORNER * facing_light);
    let stroke = mix(RIM_UNLIT, 1.0, facing_light) * descent;
    let highlight = bevel_band * stroke * SPECULAR
        + edge * stroke * EDGE_LIGHT * SPECULAR
        + fresnel * FRESNEL * bevel_band;
    // The chamfer reflects; it does not emit. Mixing toward the light's own colour at the
    // highlight's opacity keeps the stroke inside the range the backdrop has left — added
    // light saturates on bright content and the rim disappears into it — and it can never
    // exceed white, which an addition can. The energy it reflects and the light it draws
    // out of the backdrop are the same term of the Fresnel curve, seen from either side.
    col = mix(col, vec3<f32>(1.0), clamp(highlight * light_peak, 0.0, 1.0));

    let glass = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    // Preserve the group's own sharp contents over the glass, matching the Flutter
    // package's child-after-backdrop paint order.
    let output_rgb = src_col.rgb + glass * coverage * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: GlassUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
