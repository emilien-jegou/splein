// Responsibility: LiquidGlassReactNative's `scroll_edge` stage — Apple's variable blur — converted
// to WGSL for riode's single-pass composite stage.
//
// VERBATIM from `ios/ScrollEdge.metal` (`src/scroll_edge.glsl` is the same shader): `blurLOD`'s
// `r < 2 ? r * 0.5 + 1 : r` then `log2`, the `crossTap` 4-tap box at an explicit level plus its
// second offset row mixed 0.5/0.5, the mask-alpha → strength ramp, the `hard`/`soft` split at
// `uThreshold` (`step` versus `smoothstep(threshold, 1, m)`), the half-pixel early-out, the
// `radius * 0.5` tap step, and the final `mix(sharp, blurred, t * uOpacity)`.
//
// GLUE (see synthesis/wgpu/README.md):
//  1. The reference drives the ramp from a second texture (`uMask.a`, sampled at `texcoord1`).
//     riode has no mask texture and needs none: the ramp is `1 - distance-to-edge / band`, so the
//     mask is geometry. That is the same fact the reference's own comment states — "the ramp is
//     painted, which is why one shader serves top/bottom/left/right" — resolved at the edge we
//     are painting instead of baked into a texture per edge.
//  2. The reference reads its content through a **mip chain with an explicit LOD**
//     (`variable_blur_downsample_compute`). `backdrop_blurred` owns the radius-to-level mapping,
//     so the port states a sigma and the engine picks the level. `blurLOD`'s `log2` of a
//     `4-tap box at ±radius * 0.5` is a gaussian of about `radius * 0.5`, and that is the
//     conversion the lane carries.
//  3. The reference's `uContent` is the content scrolling *under* the bar, which in riode is the
//     parent capture: `backdrop_blurred` is what the pass reads, and it samples the sharp level
//     as well for the cross-fade's sharp term.
//  4. Not ported: the reference's `uTexel` lane. A texel is the content texture's, and the capture
//     the engine hands us is the region's, so the taps are stated in the sigma lane instead of
//     being derived from a size the port does not own.

// pass-uniforms: ScrollEdgeUniforms

/// Two lanes: the ramp, and which edge it runs from.
struct ScrollEdgeUniforms {
    ramp: vec4<f32>, // band length (logical px), threshold, max sigma (logical px), style (0 soft / 1 hard)
    frame: vec4<f32>, // edge (0 top, 1 bottom, 2 left, 3 right), opacity, unused, unused
};

/// Distance from the edge `u.frame.x`, in logical px. `0` on the edge, positive inward.
fn scroll_edge_distance(local: vec2<f32>, size: vec2<f32>, edge: f32) -> f32 {
    if (edge > 2.5) {
        return size.x - local.x;
    }
    if (edge > 1.5) {
        return local.x;
    }
    if (edge > 0.5) {
        return size.y - local.y;
    }
    return local.y;
}

fn pass_color(src_col: vec4<f32>, sample_pos: vec2<f32>, u: ScrollEdgeUniforms) -> vec4<f32> {
    let dpr = max(geo.dpr, 1.0);
    // The ramp is a length, so it is stated in logical px like every other length the prop layer
    // takes; the frame the shader receives is device px.
    let size = vec2<f32>(geo.width, geo.height) / dpr;
    let local = (sample_pos - vec2<f32>(geo.x, geo.y)) / dpr;
    let distance = scroll_edge_distance(local, size, u.frame.x);

    // `clamp(texture(uMask, vMaskUV).a, 0.0, 1.0)`: the ramp reads 1 at the edge, 0 at the band.
    let mask = clamp(1.0 - distance / max(u.ramp.x, 1.0), 0.0, 1.0);
    // `hard` snaps at the threshold, `soft` ramps from it — the whole visible difference between
    // NSScrollEdgeEffectStyle cases.
    var strength = smoothstep(u.ramp.y, 1.0, mask);
    if (u.ramp.w > 0.5) {
        strength = step(u.ramp.y, mask);
    }

    let sigma = u.ramp.z * strength;
    // Below half a pixel of radius the reference copies its content through untouched.
    if (sigma < 0.25) {
        return src_col;
    }

    let uv = clamp(capture_uv(sample_pos), vec2<f32>(0.0), vec2<f32>(1.0));
    let blurred = backdrop_blurred(uv, sigma);
    let k = clamp(strength * u.frame.y, 0.0, 1.0);
    // Cross-fade sharp -> blurred by the same ramp, so the transition has no seam at the threshold.
    return vec4<f32>(mix(src_col.rgb, blurred.rgb, k), max(src_col.a, blurred.a * k));
}

// The group's single entry point. `pass_color` above is this pass's body unchanged: it reads what
// the previous passes accumulated and returns what this pass makes of it.
fn pass_apply(payload: ptr<function, FragmentPayload>, u: ScrollEdgeUniforms) {
    (*payload).color = pass_color((*payload).color, (*payload).pos, u);
}
