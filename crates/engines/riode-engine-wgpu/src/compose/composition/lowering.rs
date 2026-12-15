// Responsibility: Lowers a list of passes into WGSL declarations, calls and uniform bytes.

use riode_core::foundation::{Geo, Pass};

/// The bytes a pass occupies in its group's uniform block, before alignment.
///
/// A pass counts lanes and the block is counted in bytes: this is the one place the two meet, so
/// the count a pass reports and the room the block gives it cannot be decided separately.
pub(super) fn pass_bytes(pass: &dyn Pass) -> usize {
    pass.param_lanes() * 4
}

/// Marks a pass whose uniforms the composer must rebuild from whole vec4 lanes:
/// `// pass-uniforms: Name` hands the pass one `vec4<f32>` argument per 16 bytes of its lanes,
/// in declaration order, as `Name(data[i], data[i + 1], …)`.
fn uniform_struct(src: &str) -> Option<&str> {
    src.lines()
        .find_map(|line| line.trim().strip_prefix("// pass-uniforms:"))
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

const SHADOW_UNIFORMS: &str = "\nstruct ShadowUniforms { color: vec4<f32>, params: vec4<f32>, radii: vec4<f32>, layers: array<vec4<f32>, 12>, };\n";

/// Emits each pass's own WGSL under a per-pass name, and returns the aligned uniform bytes
/// the whole group needs.
pub(super) fn push_declarations(wgsl: &mut String, passes: &[&dyn Pass]) -> usize {
    push_indexed_declarations(wgsl, passes, 0)
}

/// [`push_declarations`] with the entry points numbered from `base`.
///
/// A mask's stages are emitted into the same module as the paint's passes, so their
/// `pass_{i}_apply` names have to continue that numbering instead of restarting at zero.
pub(super) fn push_indexed_declarations(
    wgsl: &mut String,
    passes: &[&dyn Pass],
    base: usize,
) -> usize {
    let mut total = 0;
    let mut declared_shadow = false;
    for (offset, pass) in passes.iter().enumerate() {
        let idx = base + offset;
        total += aligned(pass_bytes(*pass));
        let mut src = (*pass).body().to_owned();
        if src.trim().is_empty() {
            continue;
        }
        wgsl.push_str(&format!("\n// --- Pass {idx} ---\n"));
        if src.contains("uniforms: ShadowUniforms") {
            if !declared_shadow {
                wgsl.push_str(SHADOW_UNIFORMS);
                declared_shadow = true;
            }
            src = src.replace("shadow_sd_round_box", &format!("shadow_sd_round_box_{idx}"));
        }
        // A pass may appear more than once in a group (a probe list, two identical stages), so
        // its uniform struct is per-pass just like its entry point: redefining one struct twice
        // is a shader that does not compile.
        if let Some(name) = uniform_struct(&src) {
            src = src.replace(name, &format!("{name}_{idx}"));
        }
        src = src.replace("fn pass_apply", &format!("fn pass_{idx}_apply"));
        wgsl.push_str(&src);
    }
    total
}

/// Emits the uniform block declaration for the group, at the phase's binding, and the accessor
/// every pass call reads its parameters through.
///
/// `param(i)` rather than `uniforms.data[i]` at each call site: the two lanes reach the payload
/// differently — a dynamic-offset uniform, or one ring slot per instance of an array — and this is
/// the one place that knows which, so no emitted call has to.
pub(super) fn push_uniform_declaration(
    wgsl: &mut String,
    binding: u32,
    total: usize,
    lane: super::Lane,
) {
    if total == 0 {
        return;
    }
    let lanes = total / 16;
    match lane {
        super::Lane::One => {
            wgsl.push_str(&format!(
                "\nstruct GroupUniforms {{\n    data: array<vec4<f32>, {lanes}>,\n}};\n@group(1) @binding({binding}) var<uniform> uniforms: GroupUniforms;\n"
            ));
            wgsl.push_str("\nfn param(i: u32) -> vec4<f32> {\n    return uniforms.data[i];\n}\n");
        }
        super::Lane::Instances => {
            wgsl.push_str(&param_slot(lanes, super::param_slot_bytes(total)));
            wgsl.push_str(&format!(
                "\n@group(1) @binding({binding}) var<storage, read> inst_params: array<ParamSlot>;\n"
            ));
            wgsl.push_str(
                "\nfn param(i: u32) -> vec4<f32> {\n    return inst_params[batch.params + instance].data[i];\n}\n",
            );
        }
    }
}

/// One instance's payload, padded out to the ring's slot stride so an array of these is one array
/// of instances.
fn param_slot(lanes: usize, stride: usize) -> String {
    let pad = (stride / 16).saturating_sub(lanes);
    let padding = if pad == 0 {
        String::new()
    } else {
        format!("    // The slot stride, not the payload's size: an array element is {stride} bytes.\n    pad: array<vec4<f32>, {pad}>,\n")
    };
    format!("\nstruct ParamSlot {{\n    data: array<vec4<f32>, {lanes}>,\n{padding}}};\n")
}

/// Emits one call per pass, each against the payload, with the pass's blend applied against
/// what the previous passes wrote.
pub(super) fn push_calls(wgsl: &mut String, passes: &[&dyn Pass]) {
    push_indexed_calls(wgsl, passes, 0, 0);
}

/// [`push_calls`] with the entry points numbered from `base` and the uniform lane offset
/// starting at `start` (in 16-byte lanes), which is where a mask's stages live.
pub(super) fn push_indexed_calls(
    wgsl: &mut String,
    passes: &[&dyn Pass],
    base: usize,
    start: usize,
) {
    let mut offset = start;
    for (index, pass) in passes.iter().enumerate() {
        let idx = base + index;
        let size = pass_bytes(*pass);
        let src = (*pass).body();
        // A pass with no body is a marker: `BlendMode` lands the chain, it does not paint.
        // `push_declarations` skipped its WGSL, so calling it would name a function that was
        // never emitted.
        if src.trim().is_empty() {
            continue;
        }
        let mode = pass.blend_mode();
        if !mode.is_normal() {
            wgsl.push_str("    let prev_color = payload.color;\n");
        }
        wgsl.push_str(&format!("    {}", call(idx, src, size, offset)));
        if !mode.is_normal() {
            push_blend(wgsl, mode as u8);
        }
        offset += aligned(size) / 16;
    }
}

/// One pass invocation, with its uniform argument materialised the way the pass declares it.
fn call(idx: usize, src: &str, size: usize, offset: usize) -> String {
    call_with(idx, src, size, offset, "&payload")
}

/// One pass invocation against a named payload.
///
/// The name matters for a mask stage: it runs against a scratch copy, so calling it against
/// `payload` would leave the paint untouched and read the paint's alpha back as its coverage.
pub(super) fn call_with(
    idx: usize,
    src: &str,
    size: usize,
    offset: usize,
    payload: &str,
) -> String {
    if size == 0 {
        return format!("pass_{idx}_apply({payload});");
    }
    if let Some(name) = uniform_struct(src) {
        let args = (0..aligned(size) / 16)
            .map(|slot| format!("param({})", offset + slot))
            .collect::<Vec<_>>()
            .join(", ");
        return format!(
            "let u_{idx} = {name}_{idx}({args});\n    pass_{idx}_apply({payload}, u_{idx});"
        );
    }
    if src.contains("uniforms: ShadowUniforms") {
        let layers = (0..12)
            .map(|i| format!("param({})", offset + 3 + i))
            .collect::<Vec<_>>()
            .join(", ");
        return format!(
            "pass_{idx}_apply({payload}, ShadowUniforms(param({offset}), param({}), param({}), array<vec4<f32>, 12>({layers})));",
            offset + 1,
            offset + 2
        );
    }
    if src.contains("uniforms: StrokeUniforms") {
        return format!(
            "pass_{idx}_apply({payload}, StrokeUniforms(param({offset}), param({}).x));",
            offset + 1
        );
    }
    format!("pass_{idx}_apply({payload}, param({offset}));")
}

/// Non-separable blend of one pass onto what the previous passes wrote.
fn push_blend(wgsl: &mut String, mode_id: u8) {
    wgsl.push_str(&format!(
        r#"    if (payload.color.a > 0.0 && prev_color.a > 0.0) {{
        let cb = prev_color.rgb / prev_color.a;
        let cs = payload.color.rgb / payload.color.a;
        let blended = blendMode(cb, cs, {mode_id});
        let a_src = payload.color.a;
        let a_dst = prev_color.a;
        let co = a_src * (1.0 - a_dst) * cs + a_src * a_dst * blended + (1.0 - a_src) * a_dst * cb;
        let ao = a_src + a_dst * (1.0 - a_src);
        payload.color = vec4<f32>(co, ao);
    }}
"#
    ));
}

/// Composite epilogue: fade by the quad's colour, and land non-normal blends against the
/// capture the layer opened over.
pub(super) fn push_composite_epilogue(wgsl: &mut String, mode_id: i32) {
    match mode_id {
        -1 => wgsl.push_str("    return payload.color * in.color;\n"),
        id => wgsl.push_str(&format!(
            r#"    // The capture's texels, not the render target's: a capture is a region of the parent, so its
    // texel 0 sits at `capture_x/y` in device space and holds `capture_ratio` texels per device
    // pixel. Addressing it with the render target's origin read a neighbour's pixels -- every
    // layer's origin is its own, and a class-rounded capture's is not even the layer's.
    let bd = textureLoad(
        backdrop_tex,
        vec2<i32>(floor((in.device - vec2<f32>(geo.capture_x, geo.capture_y)) * geo.capture_ratio)),
        0,
    );
    if (payload.color.a <= 0.0) {{ return vec4<f32>(0.0); }}
    if (bd.a <= 0.0) {{ return payload.color * in.color; }}
    let cb = bd.rgb / bd.a;
    let cs = payload.color.rgb / payload.color.a;
    let blended = blendMode(cb, cs, {id});
    let a_src = payload.color.a * in.color.a;
    let a_dst = bd.a;
    let co = a_src * (1.0 - a_dst) * cs + a_src * a_dst * blended + (1.0 - a_src) * a_dst * cb;
    let ao = a_src + a_dst * (1.0 - a_src);
    return vec4<f32>(co, ao);
"#
        )),
    }
}

/// Fills every pass's parameter lanes, in declaration order, and returns the lanes used.
///
/// The block is a slice of lanes and each pass gets exactly the ones it reported: the offset moves
/// by the aligned byte width divided back into lanes, so `param_lanes` and this loop cannot drift.
pub(super) fn write_params(passes: &[&dyn Pass], geo: &Geo, lanes: &mut [f32]) -> usize {
    let mut offset = 0;
    for pass in passes {
        let count = pass.param_lanes();
        if count > 0 {
            pass.params(geo, &mut lanes[offset..offset + count]);
            offset += aligned(pass_bytes(*pass)) / 4;
        }
    }
    offset
}

pub(super) fn aligned(size: usize) -> usize {
    (size + 15) & !15
}
