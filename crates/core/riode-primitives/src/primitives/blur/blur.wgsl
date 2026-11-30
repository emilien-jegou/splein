// pass-uniforms: BlurUniforms
// One pass of a backdrop blur, over whatever the layer opened on: the frosted-glass stage
// without the optics (`backdrop-filter: blur()` in CSS terms).
//
// This file used to be a *standalone module* -- its own `vs_main`, its own `src_tex`, two
// separable taps -- from before passes were composed into one group shader. A `Pass` is now a
// `pass_apply` body and nothing else, so that module had no way to be emitted: composing it
// produced a group with two vertex entry points, which is a shader that never compiles. The
// separable kernel it implemented is also the wrong tool here: the capture already carries a
// Gaussian pyramid, so the tap count was a hand-rolled substitute for a level read.
//
// What the pass does, in premultiplied colour: what is behind, blurred by the radius, *under*
// the layer's own content. `blur=8` on a panel with a translucent fill is therefore frosted
// glass -- the blur shows where the fill lets it through -- instead of a filter that erases the
// panel and paints only its backdrop.
struct BlurUniforms {
    // sigma in logical px in .x; the other three lanes are padding.
    params: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: BlurUniforms) {
    // Logical px into device px, which is what the capture's level mapping is stated in:
    // `blur_lod` turns it into a capture texel radius through `geo.capture_ratio`.
    let sigma_px = max(uniforms.params.x, 0.0) * geo.dpr;
    let backdrop = backdrop_blurred(capture_uv((*payload).pos), sigma_px);
    // Source over backdrop, both premultiplied: a fully opaque layer is unchanged, and the
    // backdrop only shows through the alpha the group has accumulated so far.
    (*payload).color = (*payload).color + backdrop * (1.0 - (*payload).color.a);
}
