// Responsibility: The surface phase's WGSL — one quad over the element box, addressed one element
// at a time or one batch at a time.

use super::Lane;

/// Vertices in the generated quad: two triangles, and the length of the corner array the vertex
/// shader indexes with `vertex_index`.
///
/// Declared here and drawn by the engine (`renderer/material_runner/surface.rs`), because the two
/// are one fact: a draw that asks for fewer vertices than the array holds leaves corners unpainted
/// and one that asks for more reads past it, and WGSL answers an out-of-bounds index with garbage
/// rather than an error. There is no topology *declaration* anywhere in the tree — every surface
/// draw is this quad — so this constant is the whole of it.
///
/// `u32` because that is the width both ends speak: `pass.draw(0..n, ..)` takes it, and the shader's
/// `@builtin(vertex_index)` is a `u32`. An `usize` here would be a cast at every call site.
pub const SURFACE_VERTICES: u32 = 6;

/// Bytes one element's geometry occupies in the ring a draw reads it from.
///
/// The engine's geo ring hands out 256-byte slots
/// (`renderer/buffers/uniforms.rs::alloc_geo_offset`), which is what makes a batch's geometry an
/// *array* of slots with `instance_index` as the address: one slot apart is one instance apart,
/// whether the shader pads itself out to that stride or not.
pub const GEO_SLOT_BYTES: usize = 256;

/// The corner table and the projection, once: the only lines the lanes do not share are the
/// binding that supplies `geo` and the index that reaches the fragment stage.
const SURFACE_QUAD: &str = r#"
    var uvs = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0)
    );
    let u = uvs[ix];
    let px = geo.x + u.x * geo.width - geo.origin_x;
    let py = geo.y + u.y * geo.height - geo.origin_y;

    var out: VertexOutput;
    out.position = vec4<f32>(
        (px / geo.surface_w) * 2.0 - 1.0,
        1.0 - (py / geo.surface_h) * 2.0,
        0.0,
        1.0
    );
    out.uv = u;
"#;

const VERTEX_OUTPUT_ONE: &str = r#"struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
"#;

const VERTEX_OUTPUT_INSTANCES: &str = r#"struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Flat: every vertex of one quad carries the same instance, and an interpolated index would be
    // a fraction that addresses nothing. `instance_index` is a vertex builtin, so this varying is
    // how the fragment stage learns which slot it is reading.
    @location(1) @interpolate(flat) instance: u32,
};
"#;

/// `ElementGeo` padded out to one ring slot, so an array of these is one array of instances.
fn geo_slot_struct() -> String {
    let pad = (GEO_SLOT_BYTES / 16).saturating_sub(super::super::ELEMENT_GEO_LANES / 4);
    format!(
        "\nstruct GeoSlot {{\n    geometry: ElementGeo,\n    // The ring's stride, not the struct's size: an array element is {GEO_SLOT_BYTES} bytes.\n    pad: array<vec4<f32>, {pad}>,\n}};\n"
    )
}

/// The instance lane's geometry: the slots array, the base the batch begins at, and the private
/// `geo` both stages fill from it.
///
/// The base is a *value*, not a dynamic offset, because wgpu will not allow one: a storage binding
/// is checked as `offset + dynamic + size <= buffer size`, so a binding that covers the whole ring
/// — which an unbounded array must — has no room to be offset at all ("maximum the binding can be
/// offset is 0 bytes"). The first slot of a batch's run is therefore a header holding the index of
/// the slots that follow it, and binding 0's offset names the header.
fn instanced_geo() -> String {
    format!(
        "{}\n/// One batch's header: the slot its elements start at, and the one its payloads start at — two\n/// rings, two indices, one header. Padded to 16 bytes because a struct is read from the uniform\n/// address space, where its size is rounded to its alignment.\nstruct BatchBase {{\n    base: u32,\n    params: u32,\n    pad: vec2<u32>,\n}}\n\n@group(0) @binding(0) var<uniform> batch: BatchBase;\n@group(0) @binding(1) var<storage, read> inst_geo: array<GeoSlot>;\n\n// Which slot this invocation belongs to: the vertex stage reads it from `instance_index`, the\n// fragment stage from the flat varying, because a fragment shader cannot read a vertex builtin.\nvar<private> instance: u32;\n\n// Filled per invocation, from that slot: every pass body and helper in the module reads the\n// element's box by this name, so neither had to learn about instancing.\nvar<private> geo: ElementGeo;\n",
        geo_slot_struct()
    )
}

/// Surface and overlay phases: a generated quad over the element box, geometry only.
///
/// One arm per [`Lane`]. A single element's box is a dynamic-offset uniform, so `geo` is a
/// binding and every invocation reads the same one. A batch's boxes are consecutive ring slots, so
/// `geo` is a *private* variable each invocation fills from its own slot.
pub(crate) fn surface_vertex(lane: Lane) -> String {
    match lane {
        Lane::One => format!(
            "\n@group(0) @binding(0) var<uniform> geo: ElementGeo;\n\n{VERTEX_OUTPUT_ONE}\n@vertex\nfn vs_main(@builtin(vertex_index) ix: u32) -> VertexOutput {{{SURFACE_QUAD}    return out;\n}}\n"
        ),
        Lane::Instances => format!(
            "{}\n{VERTEX_OUTPUT_INSTANCES}\n@vertex\nfn vs_main(@builtin(vertex_index) ix: u32, @builtin(instance_index) instance: u32) -> VertexOutput {{\n    let geo = inst_geo[batch.base + instance].geometry;{SURFACE_QUAD}    out.instance = instance;\n    return out;\n}}\n",
            instanced_geo()
        ),
    }
}

/// Surface fragment prologue: the SDF the shape chain resolved against the element box.
pub(crate) const SURFACE_PROLOGUE: &str = r#"
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
{instances}    var payload: FragmentPayload;
    payload.color = vec4<f32>(0.0);
    // The element's own box, in the frame `in.uv` spans: `xy` is the box's corner inside the quad.
    // `geo.width/height` is the quad — the box *grown* by every outward-painting pass the paint
    // declares — so a pass that measured the quad would paint that whole band itself and no
    // shadow, stroke or halo underneath it would ever be visible.
    let box_local = vec4<f32>(
        geo.content_x,
        geo.content_y,
        max(geo.content_width, 1.0),
        max(geo.content_height, 1.0),
    );
    // Element-local, then device-absolute: an SDF is written against the element, a capture
    // against the surface, and neither has to know which phase it is running in.
    payload.local = in.uv * vec2<f32>(geo.width, geo.height) - box_local.xy;
    payload.pos = element_box().xy + payload.local;
    payload.uv = payload.local / box_local.zw;
    payload.normal = vec3<f32>(0.0, 0.0, 1.0);

    let half_dim = box_local.zw * 0.5;
    let p = payload.local - half_dim;
    let d = abs(p) - half_dim;
    payload.dist = length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
"#;

/// The surface prologue, with the instance lane's two lines where its body starts.
pub(crate) fn surface_prologue(lane: Lane) -> String {
    SURFACE_PROLOGUE.replace("{instances}", &fragment_instance(lane))
}

/// The slot this fragment belongs to, and the box that slot names.
fn fragment_instance(lane: Lane) -> String {
    match lane {
        Lane::One => String::new(),
        Lane::Instances => {
            "    instance = in.instance;\n    geo = inst_geo[batch.base + in.instance].geometry;\n".to_owned()
        }
    }
}

/// A group that begins from the group before it, sampled as a texture.
///
/// The previous group's output is a target of this phase's own size, in its own texel space:
/// `geo.origin_x/y` is the device origin of that target, so the difference is the texel. The
/// assignment overrides `payload.color` after the prologue: every phase's base is already
/// written (transparent, or the layer's content), and this replaces it.
/// Surface and overlay prologues that sample the parent capture: one sharp tap at this
/// fragment, the same `payload.backdrop` a composite pass gets.
///
/// The surface phase has no `content_tex`, so the element's own box is the only place a
/// fragment can be: `payload.pos` is already device-absolute, so it addresses the capture
/// directly. A pass that wants a blurred level asks the sampler for it (`blur_lod`); this
/// field is one sample, never a filter.
pub(crate) const SURFACE_BACKDROP: &str = r#"
    payload.backdrop = sample_backdrop(capture_uv(payload.pos), 0.0);
"#;
