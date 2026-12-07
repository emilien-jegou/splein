// Responsibility: The stages core itself paints with — a flat solid, and the presence exit fade —
// as sources the paint crate owns. They live here rather than in `riode-core` because a crate that
// carries no rasterizer carries no shader dialect either (`roadmap/architecture.md`).

/// The flat-colour stage: SDF coverage against the distance the geometry carries.
pub const SOLID_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let coverage = sdf_coverage((*payload).dist);
    let src = uniforms;

    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

/// The presence exit fade: the run's own colour, scaled by the layer's opacity.
pub const EXIT_FADE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    (*payload).color = (*payload).color * uniforms.x;
}
"#;
