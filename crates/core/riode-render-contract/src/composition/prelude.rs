// Responsibility: The WGSL preludes every composed pass group is built on.

/// The payload every pass receives, in every phase.
pub(crate) const PAYLOAD: &str = r#"
struct FragmentPayload {
    color: vec4<f32>,     // Accumulated premultiplied color
    dist: f32,            // Signed distance to element edge (SDF)
    pos: vec2<f32>,       // Device-space position, the same absolute pixels in every phase
    local: vec2<f32>,     // The same fragment in the element box's own space: [0, box] inside it
    uv: vec2<f32>,        // The same, normalized: [0.0..1.0] over the box, outside it in the band
    normal: vec3<f32>,    // Surface normal vector (derived from SDF gradient / lens)
    backdrop: vec4<f32>,  // One sample of the parent capture at this pixel
};

/// One struct for every phase: a pass reads the same field names whether it runs on the
/// node's surface or composes an isolated layer.
struct ElementGeo {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    surface_w: f32,
    surface_h: f32,
    dpr: f32,
    time: f32,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_height: f32,
    // Device-space origin of the render target. Region-sized layer targets render into
    // their own texel space, so absolute positions subtract it.
    origin_x: f32,
    origin_y: f32,
    // Device-space rect of the parent capture a composite pass samples. A capture is a
    // *region*, not the whole surface: without its origin, absolute coordinates cannot be
    // turned into its texel space at all.
    capture_x: f32,
    capture_y: f32,
    capture_width: f32,
    capture_height: f32,
    // Capture texels per device pixel. A capture is a copy of the parent target, so it lives on
    // the parent's grid: `1.0` for a surface-sized parent, and the parent's own resolution when
    // that layer declared one. It is what turns a pass's device-px radius into the level of the
    // chain the capture carries (see `blur_lod`).
    capture_ratio: f32,
    // What a read outside the capture means (`Boundary::id`, II.10.1): 0 clamp (the edge texel,
    // what every read did before the policy was declarable) or 1 transparent (contributes
    // nothing).
    boundary: f32,
};

/// The element's own box in device px: `[x, y, w, h]`, absolute.
///
/// Not `geo.x/y/width/height`. Those lanes are the quad the draw covers, which is the box *grown*
/// by every outward-painting pass the paint declares — a shadow, a stroke, a lens that paints a
/// halo — because the vertex stage has to rasterise that band. A pass that measures the element
/// (its centre, its radius, its rim) reads the box from here, and one that measures the covered
/// area reads the lanes. The two are the same rect until a paint paints outward, which is what
/// makes picking the wrong one silent.
fn element_box() -> vec4<f32> {
    return vec4<f32>(
        geo.x + geo.content_x,
        geo.y + geo.content_y,
        max(geo.content_width, 1.0),
        max(geo.content_height, 1.0),
    );
}

/// The capture's size in device px, guarded so an unbound capture still divides safely.
fn capture_size() -> vec2<f32> {
    return max(vec2<f32>(geo.capture_width, geo.capture_height), vec2<f32>(1.0));
}

/// Absolute device position (the space a composite pass's `pos` is in once the target origin
/// is added) into capture uv. Every capture read goes through this: dividing by the
/// texture's dimensions instead is only correct when the capture starts at the surface
/// origin, which it does not for any region-sized layer.
fn capture_uv(abs_pos: vec2<f32>) -> vec2<f32> {
    return (abs_pos - vec2<f32>(geo.capture_x, geo.capture_y)) / capture_size();
}

/// The capture uv a read lands on, under the declared boundary policy.
///
/// Clamp is what every capture read did before the policy was declarable, and it is the default,
/// so a paint that declares nothing reads exactly what it used to. It is also the only *landing*
/// policy there is: both surviving policies decide what an outside read is worth
/// (`boundary_covers`), and neither moves it, because folding a uv back inside the texture
/// addresses texels the capture's copy never filled — see `Boundary`, which records that
/// measurement.
fn boundary_uv(uv_in: vec2<f32>) -> vec2<f32> {
    let mode = geo.boundary;
    // Clamp, and transparent by the same arithmetic: transparent is decided by
    // `boundary_covers`, so where the read lands only has to be inside the texture.
    return clamp(uv_in, vec2<f32>(0.0), vec2<f32>(1.0));
}

/// Zero when the declared policy is transparent and the read lands outside the capture.
fn boundary_covers(uv_in: vec2<f32>) -> f32 {
    if (geo.boundary < 0.5 || geo.boundary > 1.5) {
        return 1.0;
    }
    let inside = all(uv_in >= vec2<f32>(0.0)) && all(uv_in <= vec2<f32>(1.0));
    return select(0.0, 1.0, inside);
}

"#;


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

/// Surface and overlay phases: a generated quad over the element box, geometry only.
pub(crate) const SURFACE_VERTEX: &str = r#"
@group(0) @binding(0) var<uniform> geo: ElementGeo;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) ix: u32) -> VertexOutput {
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
    return out;
}
"#;

/// Surface and overlay phases, when the group samples the parent capture.
///
/// The two bindings carry the names the composite phase uses, in a group of their own: the
/// material path's geo and uniform groups are cached (dynamic offsets), while a capture is
/// per-layer and has to be bound per draw. The group index follows the uniform group, which
/// a shape-only group does not have — see [`capture_group`]. Declaring the same names in
/// every phase is what lets one pass body sample the backdrop wherever it runs.
pub(crate) fn surface_capture(group: u32) -> String {
    format!(
        "\n@group({group}) @binding(0) var backdrop_tex: texture_2d<f32>;\n\
         @group({group}) @binding(1) var pass_sampler: sampler;\n"
    )
}

/// Composite phase: batched quads from the vertex buffer, onto the parent target.
pub(crate) const COMPOSITE_HEADER: &str = r#"
struct Ortho {
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
};

@group(0) @binding(0) var<uniform> ortho: Ortho;
@group(0) @binding(1) var<uniform> geo: ElementGeo;

// The node's own content: what the layer produced.
@group(1) @binding(0) var content_tex: texture_2d<f32>;
// The parent capture: what was behind the layer when it opened.
@group(1) @binding(1) var backdrop_tex: texture_2d<f32>;
@group(1) @binding(2) var pass_sampler: sampler;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};
struct Vout {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    // The fragment's device position, interpolated from the quad's own device vertices.
    // The builtin `pos` is in the render target's texels, which equals device px only while
    // the target holds one texel per device pixel: a region-sized or supersampled target
    // reports a scaled position. Carrying the device value through the quad is exact for
    // every target, and is what absolute reads (`payload.pos`, a capture uv) are in.
    @location(1) device: vec2<f32>,
};

@vertex
fn vs_main(in: Vin) -> Vout {
    var out: Vout;
    let nx = ((in.pos.x - ortho.ox) / ortho.w) * 2.0 - 1.0;
    let ny = 1.0 - ((in.pos.y - ortho.oy) / ortho.h) * 2.0;
    out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
    out.color = in.color;
    out.device = in.pos;
    return out;
}
"#;

/// Surface fragment prologue: the SDF the shape chain resolved against the element box.
pub(crate) const SURFACE_PROLOGUE: &str = r#"
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var payload: FragmentPayload;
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

/// A group that begins from the group before it, sampled as a texture.
///
/// The previous group's output is a target of this phase's own size, in its own texel space:
/// `geo.origin_x/y` is the device origin of that target, so the difference is the texel. The
/// assignment overrides `payload.color` after the prologue: every phase's base is already
/// written (transparent, or the layer's content), and this replaces it.
pub(crate) fn accumulated(group: u32) -> String {
    format!(
        "\n@group({group}) @binding(0) var accumulated_tex: texture_2d<f32>;\n\
         @group({group}) @binding(1) var accumulated_sampler: sampler;\n"
    )
}

/// The sRGB transfer pair, and the two statements that wrap a group written in gamma space.
///
/// `Space` is a property of the whole group, so the engine adapts at the group's boundary and
/// not inside each pass: encoding before the first pass and decoding after the last means a
/// pass body sees exactly one convention, and no two passes can double-apply a conversion.
/// Both statements work on straight colour and keep the alpha channel linear: premultiplied
/// encoding would encode `rgb * a`, which is not what a pass expects to read back.
pub(crate) const SPACE_ADAPT: &str = r#"
fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = vec3<f32>(1.055) * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4))
        - vec3<f32>(0.055);
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((max(c, vec3<f32>(0.0)) + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

/// The group's colour, encoded into the space its passes are written in.
fn to_gamma_space(color: vec4<f32>) -> vec4<f32> {
    if (color.a <= 0.0) {
        return color;
    }
    return vec4<f32>(srgb_encode(color.rgb / color.a) * color.a, color.a);
}

/// And back into linear light, which is what every later group and the display expect.
fn to_linear_space(color: vec4<f32>) -> vec4<f32> {
    if (color.a <= 0.0) {
        return color;
    }
    return vec4<f32>(srgb_decode(color.rgb / color.a) * color.a, color.a);
}
"#;

/// Encodes the group's accumulation into gamma space, at the group's first pass.
pub(crate) const GAMMA_IN: &str = r#"
    // This group's passes declare `Space::Gamma`: hand them encoded colour.
    payload.color = to_gamma_space(payload.color);
"#;

/// Decodes it back, after the group's last pass and before anything lands.
pub(crate) const GAMMA_OUT: &str = r#"
    payload.color = to_linear_space(payload.color);
"#;

/// The statement that replaces the prologue's base colour with the accumulated one.
pub(crate) const ACCUMULATED_COLOR: &str = r#"
    // The previous group's output, at this fragment. Its target is this phase's target, so
    // `pos - origin` is the offset inside it; the extent that turns that offset into a uv is the
    // target's *device* extent, not its texel count — a supersampled target holds more texels
    // than the box it covers, and dividing by them samples the wrong place.
    let accumulated_size = max(vec2<f32>(geo.surface_w, geo.surface_h), vec2<f32>(1.0));
    payload.color = textureSampleLevel(
        accumulated_tex,
        accumulated_sampler,
        (payload.pos - vec2<f32>(geo.origin_x, geo.origin_y)) / accumulated_size,
        0.0,
    );
"#;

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

/// Composite fragment prologue: the layer's content becomes the payload's colour, and the
/// capture its backdrop. A region-sized source must not clamp-sample its edge across the
/// rest of the (larger) output quad; outside the source is transparent.
///
/// Every absolute quantity here is device-space, and comes from the quad's interpolated
/// device position rather than the framebuffer texel: the in.pos in the builtin is in the
/// target's own texels. Device space is what `content_*` and `capture_*` are stated in, so
/// the conversion below holds whether the target holds one texel per device pixel or not.
pub(crate) const COMPOSITE_PROLOGUE: &str = r#"
@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    // The layer's content texture: the whole target the chain draws, which is `origin` grown by
    // `surface`. Not `content`, which is the element's box inside the same target and would read
    // the top-left fraction of it, scaled by the paint's own outward reach.
    let src_origin = vec2<f32>(geo.origin_x, geo.origin_y);
    let src_size = max(vec2<f32>(geo.surface_w, geo.surface_h), vec2<f32>(1.0));
    let uv_sample = (in.device - src_origin) / src_size;
    if (uv_sample.x < 0.0 || uv_sample.y < 0.0 || uv_sample.x > 1.0 || uv_sample.y > 1.0) {
        return vec4<f32>(0.0);
    }

    var payload: FragmentPayload;
    payload.color = textureSampleLevel(content_tex, pass_sampler, uv_sample, 0.0);
    payload.pos = in.device;
    payload.local = in.device - vec2<f32>(ortho.ox, ortho.oy);
    payload.uv = uv_sample;
    payload.normal = vec3<f32>(0.0, 0.0, 1.0);
    payload.backdrop = sample_backdrop(capture_uv(in.device), 0.0);
    payload.dist = 0.0;
"#;

/// The capture sampler, which lives in its own module: the level mapping, the two extent
/// rules and the elliptical tap set.
pub(crate) use super::sampling::{blur_block, lod_block};
