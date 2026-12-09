// Responsibility: `Kyant0/AndroidLiquidGlass` lens + highlight, converted from AGSL to
// WGSL for riode's single-pass composite stage.
//
// VERBATIM: `radiusAt`, `sdRoundedRect`, `gradSdRoundedRect`, `circleMap`, the
// refraction `d`/`grad`/`refractedCoord` expressions and the seven dispersion taps,
// including the per-tap weights (1/3.5, 1/3, 1/7) and the signed
// `(x*y)/(halfX*halfY)` dispersion factor. Source:
// `liquid/AndroidLiquidGlass/backdrop/.../internal/Shaders.kt`.
//
// GLUE (see synthesis/wgpu/README.md): `content.eval()` becomes a `backdrop_tex` sample;
// the AGSL RenderEffect chain is split: vibrancy stays in this pass, and the blur it
// chains is the engine's backdrop pre-pass (stage-declared sigma), not a tap loop here;
// the separate additive highlight stroke becomes an in-shader term; the host's
// shape clip becomes our own coverage term; the element and backdrop coordinates are
// derived from `abs_pos`, which also covers a nested layer.

// pass-uniforms: AndroidLensUniforms

struct AndroidLensUniforms {
    box: vec4<f32>,   // half_w, half_h (device px), refraction_height px, refraction_amount px (negated)
    radii: vec4<f32>, // tl, tr, br, bl (device px)
    opt: vec4<f32>,   // depth_effect 0/1, chromatic_aberration 0/1, blur sigma px (engine), vibrancy
    light: vec4<f32>, // light angle rad, highlight falloff, highlight alpha, highlight half-width px
};
// `opt.z` (the host's `blurRadiusDp`) is not sampled here: it is the sigma the stage
// declares through `backdrop_blur()`, and the engine blurs the snapshot before this pass.

// --- AGSL: RoundedRectSDF, verbatim ------------------------------------------------

fn ad_radius_at(centered: vec2<f32>, radii: vec4<f32>) -> f32 {
    if (centered.x >= 0.0) {
        if (centered.y <= 0.0) {
            return radii.y;
        }
        return radii.z;
    }
    if (centered.y <= 0.0) {
        return radii.x;
    }
    return radii.w;
}

fn ad_sd_rounded_rect(coord: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let corner = abs(coord) - (half_size - vec2<f32>(radius));
    let outside = length(max(corner, vec2<f32>(0.0))) - radius;
    let inside = min(max(corner.x, corner.y), 0.0);
    return outside + inside;
}

fn ad_grad_sd_rounded_rect(coord: vec2<f32>, half_size: vec2<f32>, radius: f32) -> vec2<f32> {
    let corner = abs(coord) - (half_size - vec2<f32>(radius));
    if (corner.x >= 0.0 || corner.y >= 0.0) {
        return sign(coord) * normalize(max(corner, vec2<f32>(0.0)));
    }
    let grad_x = step(corner.y, corner.x);
    return sign(coord) * vec2<f32>(grad_x, 1.0 - grad_x);
}

fn ad_circle_map(x: f32) -> f32 {
    return 1.0 - sqrt(max(1.0 - x * x, 0.0));
}

// --- Backdrop ----------------------------------------------------------------------
//
// `backdrop_tex` is the surface-sized backdrop snapshot, so a device-space position is a
// UV once divided by the texture size. Samples come back premultiplied.

fn ad_uv(position: vec2<f32>) -> vec2<f32> {
    return clamp(capture_uv(position), vec2<f32>(0.0), vec2<f32>(1.0));
}

fn ad_dims() -> vec2<f32> {
    return capture_size();
}

// Upstream is a Skia `RenderEffect` chain, and Skia grades **encoded** values: the AGSL
// `content.eval` reads an sRGB image and `colorControlsColorFilter` runs on what it returns.
// riode's target and snapshots are linear, so the boundary has to be crossed twice, here and
// nowhere else -- the same shape the RN ports use (`rn_tap` re-encodes on read, the result is
// linearised before it composites). Without the pair the saturation matrix ran on linear light,
// which is why this card was the one of the four that disagreed with its siblings *in the same
// frame*: a 1.5x saturation is a different operator either side of the curve.
fn ad_encode(c: f32) -> f32 {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, 0.0), 0.4166666666666667) - 0.055;
    return select(hi, lo, c <= 0.0031308);
}

fn ad_decode(c: f32) -> f32 {
    let lo = c / 12.92;
    let hi = pow((max(c, 0.0) + 0.055) / 1.055, 2.4);
    return select(hi, lo, c <= 0.04045);
}

fn ad_encode3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(ad_encode(c.r), ad_encode(c.g), ad_encode(c.b));
}

fn ad_decode3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(ad_decode(c.r), ad_decode(c.g), ad_decode(c.b));
}

// Android's `vibrancy()` colour matrix: `colorControlsColorFilter(saturation = 1.5)`
// with contrast 1 and brightness 0. Unpremultiplied, then re-premultiplied.
fn ad_vibrancy(color: vec4<f32>, saturation: f32) -> vec4<f32> {
    if (saturation <= 0.0) {
        return color;
    }
    // 1e-5, not 1/255: the intermediates are Rgba16Float, so alpha below one 8-bit step is
    // genuine -- and dividing by a larger floor than the true alpha darkens the haze outside
    // a blurred silhouette into a fringe.
    let alpha = max(color.a, 1e-5);
    let rgb = color.rgb / alpha;
    let inv = 1.0 - saturation;
    let lr = 0.213 * inv;
    let lg = 0.715 * inv;
    let lb = 0.072 * inv;
    let out = vec3<f32>(
        (lr + saturation) * rgb.x + lg * rgb.y + lb * rgb.z,
        lr * rgb.x + (lg + saturation) * rgb.y + lb * rgb.z,
        lr * rgb.x + lg * rgb.y + (lb + saturation) * rgb.z,
    );
    return vec4<f32>(out * alpha, color.a);
}

// `RenderEffect.createBlurEffect` is a real host pass in the original. It is the engine's
// backdrop pre-pass here (`backdrop_blur`), so this is a single tap and no kernel: what the
// lens reads has already been blurred by the same separable Gaussian an element
// `filter: blur()` gets, instead of a 3x3 stand-in.
//
// The tap takes explicit gradients rather than a level. A lens *compresses* the backdrop:
// at the band's steepest point the refracted position moves about two pixels per pixel, so
// a level-0 tap undersamples the very edge it is bending, and the compression shows up as
// a jagged step along the bent contour. Handing the sampler `dpdx`/`dpdy` of the refracted
// position makes it pick the level that matches that minification -- which is why the
// snapshot needs a mip chain even though nothing here reads a level by name.
fn ad_backdrop(
    position: vec2<f32>,
    grad_x: vec2<f32>,
    grad_y: vec2<f32>,
    vibrancy: f32,
    sigma: f32,
) -> vec4<f32> {
    let raw = textureSampleLevel(
        backdrop_tex,
        pass_sampler,
        ad_uv(position),
        max(blur_lod(sigma), max(blur_lod_jacobian(grad_x, grad_y), 0.0)),
    );
    // Encode, grade, and hand back linear: the grade is the only thing that needs the encoded
    // value, so the conversion brackets the matrix rather than the whole pass.
    let alpha = max(raw.a, 1.0e-5);
    let encoded = vec4<f32>(ad_encode3(raw.rgb / alpha) * alpha, raw.a);
    let graded = ad_vibrancy(encoded, vibrancy);
    let graded_alpha = max(graded.a, 1.0e-5);
    return vec4<f32>(ad_decode3(graded.rgb / graded_alpha) * graded_alpha, graded.a);
}

// `RefractionWithDispersion`'s seven taps, verbatim in weight and order.
fn ad_disperse(
    refracted: vec2<f32>,
    dispersed: vec2<f32>,
    grad_x: vec2<f32>,
    grad_y: vec2<f32>,
    vibrancy: f32,
    sigma: f32,
) -> vec4<f32> {
    var color = vec4<f32>(0.0);

    let red = ad_backdrop(refracted + dispersed, grad_x, grad_y, vibrancy, sigma);
    color.r += red.r / 3.5;
    color.a += red.a / 7.0;

    let orange = ad_backdrop(refracted + dispersed * (2.0 / 3.0), grad_x, grad_y, vibrancy, sigma);
    color.r += orange.r / 3.5;
    color.g += orange.g / 7.0;
    color.a += orange.a / 7.0;

    let yellow = ad_backdrop(refracted + dispersed * (1.0 / 3.0), grad_x, grad_y, vibrancy, sigma);
    color.r += yellow.r / 3.5;
    color.g += yellow.g / 3.5;
    color.a += yellow.a / 7.0;

    let green = ad_backdrop(refracted, grad_x, grad_y, vibrancy, sigma);
    color.g += green.g / 3.5;
    color.a += green.a / 7.0;

    let cyan = ad_backdrop(refracted - dispersed * (1.0 / 3.0), grad_x, grad_y, vibrancy, sigma);
    color.g += cyan.g / 3.5;
    color.b += cyan.b / 3.0;
    color.a += cyan.a / 7.0;

    let blue = ad_backdrop(refracted - dispersed * (2.0 / 3.0), grad_x, grad_y, vibrancy, sigma);
    color.b += blue.b / 3.0;
    color.a += blue.a / 7.0;

    let purple = ad_backdrop(refracted - dispersed, grad_x, grad_y, vibrancy, sigma);
    color.r += purple.r / 7.0;
    color.b += purple.b / 3.0;
    color.a += purple.a / 7.0;

    return color;
}

fn pass_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    u: AndroidLensUniforms,
) -> vec4<f32> {
    // Lengths arrive in logical px (`Geo` carries no DPR); the element is device px.
    let dp = geo.dpr;
    let half_size = u.box.xy * dp;
    let refraction_height = u.box.z * dp;
    let amount = u.box.w * dp;
    let radii = u.radii * dp;
    let rim_width = u.light.w * dp;
    let dims = ad_dims();
    let vibrancy = u.opt.w;
    // `blurRadiusDp` in points, in the device px the chain's levels are measured in.
    let sigma = u.opt.z * dp;
    // `sample_pos` is target-local; the backdrop snapshot and `geo` are surface-absolute.
    // `sample_pos` is the payload's device-absolute position: the same in every phase.
    let abs_pos = sample_pos;

    let centered = abs_pos - (vec2<f32>(geo.x, geo.y) + half_size);
    let radius = ad_radius_at(centered, radii);
    let sd_raw = ad_sd_rounded_rect(centered, half_size, radius);

    // The lens field is evaluated for every fragment, not inside the band branch: the
    // sampler's gradients are only defined in uniform control flow, and the compression
    // they describe is what has to reach the tap. Clamping the circle map's input
    // reproduces the original early-out -- past the band the displacement is 0, so the
    // refracted position collapses onto the fragment's own.
    let band_t = clamp(1.0 + min(sd_raw, 0.0) / refraction_height, 0.0, 1.0);
    // `amount` is already negated by the host, as `Lens.kt` does.
    let d = ad_circle_map(band_t) * amount;
    let grad_radius = min(radius * 1.5, min(half_size.x, half_size.y));
    let depth = u.opt.x * normalize(centered + vec2<f32>(1.0e-6, 1.0e-6));
    let raw_grad = ad_grad_sd_rounded_rect(centered, half_size, grad_radius) + depth;
    // `normalize(gradSd + depthEffect * normalize(centered))`, `Refraction.agsl:54`. Both terms
    // are unit vectors, so the un-normalised sum carries `|raw| = 2·cos(θ/2)`: exact only where
    // the two oppose (the diagonal) and 2 at mid-side, which is where the demo's cards put their
    // widest band. The un-normalised form tapped twice the distance upstream does.
    //
    // The sum is zero at the exact centre of a square-ish card with the depth term on, where the
    // two oppose exactly; `normalize` would be NaN there and the field is unused there, so a unit
    // fallback is enough.
    let grad = select(vec2<f32>(0.0, 1.0), normalize(raw_grad), length(raw_grad) > 1.0e-6);
    let refracted = abs_pos + d * grad;
    let warp_x = dpdx(refracted) / dims;
    let warp_y = dpdy(refracted) / dims;
    let warped = -sd_raw < refraction_height;

    var face = vec4<f32>(0.0);
    if (warped) {
        if (u.opt.y < 0.5) {
            face = ad_backdrop(refracted, warp_x, warp_y, vibrancy, sigma);
        } else {
            let dispersion = (centered.x * centered.y) / (half_size.x * half_size.y);
            face = ad_disperse(refracted, d * grad * dispersion, warp_x, warp_y, vibrancy, sigma);
        }
    } else {
        // Verbatim early-out: deeper than the band, the backdrop is untouched.
        face = ad_backdrop(abs_pos, warp_x, warp_y, vibrancy, sigma);
    }

    // Highlight: `DefaultHighlight.agsl` re-derives the field rather than reusing the lens's —
    // no depth term, and already unit — then strokes the outline at `2 x width` clipped to the
    // shape, so what survives inside is a band of `width` at *constant* intensity with a hard
    // edge where the stroke's inner boundary is. Three things follow that the lens's field cannot
    // give: the intensity is `light.z` at its peak (the lens's field reaches `2·light.z` on the
    // bright half), the arc sits where `angle` puts it (the depth term rotates it toward the
    // centre), and the band is lens-independent (`warped` is about refraction, not about a
    // stroke). The one-pixel `clamp` is the stroke's own anti-aliased edge.
    if (u.light.z > 0.0) {
        let light_dir = vec2<f32>(cos(u.light.x), sin(u.light.x));
        let rim_grad = ad_grad_sd_rounded_rect(centered, half_size, grad_radius);
        let intensity = pow(abs(dot(rim_grad, light_dir)), u.light.y);
        let band = clamp(rim_width + sd_raw, 0.0, 1.0);
        face = vec4<f32>(face.rgb + vec3<f32>(intensity * band * u.light.z), face.a);
    }

    // Host shape clip -> our own one-pixel coverage.
    let coverage = 1.0 - smoothstep(-0.5, 0.5, sd_raw);
    if (coverage <= 0.0) {
        return src_col;
    }

    let glass = face.rgb * coverage;
    let output_rgb = src_col.rgb + glass * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads
// what the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: AndroidLensUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, geo, u);
}
