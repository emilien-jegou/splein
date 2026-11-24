struct GlassUniforms {
    controls_a: vec4<f32>, // angle degrees, light, refraction, depth
    controls_b: vec4<f32>, // dispersion, frost, splay, shape exponent
    radii: vec4<f32>,      // tl, tr, br, bl in logical px
};

fn glass_sd_superellipse(p: vec2<f32>, half_size: vec2<f32>, r: f32, n: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r);
    let outside = max(q, vec2<f32>(0.0));
    let curved = pow(pow(outside.x, n) + pow(outside.y, n), 1.0 / n);
    return curved + min(max(q.x, q.y), 0.0) - r;
}

fn glass_distance(local: vec2<f32>, geo: ElementGeo, uniforms: GlassUniforms) -> f32 {
    let half_size = vec2<f32>(geo.width, geo.height) * 0.5;
    var radius = uniforms.radii.x;
    if (local.x > 0.0 && local.y < 0.0) {
        radius = uniforms.radii.y;
    } else if (local.x > 0.0 && local.y > 0.0) {
        radius = uniforms.radii.z;
    } else if (local.x <= 0.0 && local.y > 0.0) {
        radius = uniforms.radii.w;
    }
    radius = clamp(radius * geo.dpr, 0.0, min(half_size.x, half_size.y));
    // `geo` carries resolved radii but not the authored superellipse
    // exponent; that value is packed into controls_b.w by write_uniforms.
    let n = select(2.0, max(uniforms.controls_b.w, 1.0), uniforms.controls_b.w > 0.0);
    return glass_sd_superellipse(local, half_size, radius, n);
}

fn glass_backdrop_at(position: vec2<f32>) -> vec4<f32> {
    let dimensions = vec2<f32>(textureDimensions(dst_tex));
    let uv = clamp(position / dimensions, vec2<f32>(0.0), vec2<f32>(1.0));
    let sampled = textureSampleLevel(dst_tex, effect_sampler, uv, 0.0);
    let alpha = max(sampled.a, 1.0 / 255.0);
    return vec4<f32>(sampled.rgb / alpha, sampled.a);
}

fn glass_blur_at(position: vec2<f32>, sigma: f32) -> vec4<f32> {
    if (sigma < 0.5) {
        return glass_backdrop_at(position);
    }
    // A separable five-tap binomial approximation to a Gaussian. Flutter's
    // ImageFilter.blur is the upstream reference; this keeps the shader tap
    // count bounded while approximating its sigma and mirrored crop behavior.
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < 5; y++) {
        var weight_y = 1.0;
        if (y == 1 || y == 3) {
            weight_y = 4.0;
        } else if (y == 2) {
            weight_y = 6.0;
        }
        for (var x = 0; x < 5; x++) {
            var weight_x = 1.0;
            if (x == 1 || x == 3) {
                weight_x = 4.0;
            } else if (x == 2) {
                weight_x = 6.0;
            }
            let offset = vec2<f32>(f32(x - 2), f32(y - 2)) * sigma;
            sum += glass_backdrop_at(position + offset) * weight_x * weight_y;
        }
    }
    return sum / 256.0;
}

fn glass_overlay_light(base: vec3<f32>, strength: f32) -> vec3<f32> {
    let over = select(vec3<f32>(2.0) * base, vec3<f32>(1.0), base >= vec3<f32>(0.5));
    return mix(base, over, clamp(strength, 0.0, 1.0));
}

fn effect_apply_color(
    src_col: vec4<f32>,
    sample_pos: vec2<f32>,
    geo: ElementGeo,
    uniforms: GlassUniforms,
) -> vec4<f32> {
    let local = sample_pos - (vec2<f32>(geo.x, geo.y) + vec2<f32>(geo.width, geo.height) * 0.5);
    let half_size = vec2<f32>(geo.width, geo.height) * 0.5;
    let d = glass_distance(local, geo, uniforms);
    let coverage = 1.0 - smoothstep(-0.75, 0.75, d);
    if (coverage <= 0.0) {
        return src_col;
    }

    let dx = glass_distance(local + vec2<f32>(1.0, 0.0), geo, uniforms)
        - glass_distance(local - vec2<f32>(1.0, 0.0), geo, uniforms);
    let dy = glass_distance(local + vec2<f32>(0.0, 1.0), geo, uniforms)
        - glass_distance(local - vec2<f32>(0.0, 1.0), geo, uniforms);
    let normal_gradient = vec2<f32>(dx, dy);
    let normal = normal_gradient / max(length(normal_gradient), 1e-5);
    let depth = max(
        min(clamp(uniforms.controls_a.w, 0.0, 100.0) * geo.dpr, min(half_size.x, half_size.y)),
        geo.dpr
    );
    let t = clamp(1.0 - max(-d, 0.0) / max(depth, 1.0), 0.0, 1.0);
    let lens = pow(t, mix(2.0, 1.0, uniforms.controls_b.z));
    let shift = lens * depth * uniforms.controls_a.z * 0.6;
    let dispersion = uniforms.controls_b.x * 0.25;
    let offset = -normal * shift;
    let red = glass_blur_at(sample_pos + offset * (1.0 - dispersion), uniforms.controls_b.y * 0.35 * geo.dpr).r;
    let green = glass_blur_at(sample_pos + offset, uniforms.controls_b.y * 0.35 * geo.dpr).g;
    let blue = glass_blur_at(sample_pos + offset * (1.0 + dispersion), uniforms.controls_b.y * 0.35 * geo.dpr).b;
    var glass = vec4<f32>(red, green, blue, 1.0);

    // Directional Figma-style bevel approximation. Keep it backdrop-aware:
    // the broad glow is an overlay-light term, not a white opaque stroke.
    let angle = uniforms.controls_a.x * 0.017453292519943295;
    let light_dir = vec2<f32>(sin(angle), -cos(angle));
    let light_peak = clamp(uniforms.controls_a.y, 0.0, 1.0);
    let reach = max(dot(abs(light_dir), half_size), 1.0);
    let gradient_t = clamp(0.5 - dot(local, light_dir) / (2.0 * reach), 0.0, 1.0);
    let floor_alpha = 0.04;
    let opposite_alpha = 0.85;
    var gradient_alpha = floor_alpha;
    if (gradient_t < 0.4) {
        gradient_alpha = mix(1.0, floor_alpha, gradient_t / 0.4);
    } else if (gradient_t > 0.6) {
        gradient_alpha = mix(floor_alpha, opposite_alpha, (gradient_t - 0.6) / 0.4);
    }
    let inside_distance = max(-d, 0.0);
    // Flutter strokes a 2*bevel-wide outline and blurs it by 0.35*bevel,
    // then clips it to the silhouette. This leaves a broad filled bevel band.
    let bevel_mask = 1.0 - smoothstep(depth, depth + 1.05 * depth, inside_distance);
    let glow_alpha = 0.45 * 1.3 * light_peak * gradient_alpha * bevel_mask;
    let glow = clamp(glow_alpha, 0.0, 1.0);
    glass = vec4<f32>(glass_overlay_light(glass.rgb, glow), 1.0);

    let rim_dot = dot(normal, light_dir);
    let rim_side = select(0.85, 1.0, rim_dot >= 0.0);
    let rim_facing = pow(abs(rim_dot), 1.2);
    let rim_brightness = 0.04 + (1.0 - 0.04) * rim_facing * rim_side;
    let rim_strength = 0.9 * 0.55 * light_peak * rim_brightness;
    let rim_mask = 1.0 - smoothstep(1.0 * geo.dpr, 1.5 * geo.dpr, inside_distance);
    glass = vec4<f32>(mix(glass.rgb, vec3<f32>(1.0), rim_mask * rim_strength), 1.0);

    // Preserve the group's own sharp contents over the glass, matching the
    // Flutter package's child-after-backdrop paint order.
    let output_rgb = src_col.rgb + glass.rgb * coverage * (1.0 - src_col.a);
    let output_alpha = src_col.a + coverage * (1.0 - src_col.a);
    return vec4<f32>(output_rgb, output_alpha);
}
