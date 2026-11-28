// Responsibility: The WGSL preludes every composed pass group is built on.

/// The payload every pass receives, in every phase.
pub(crate) const PAYLOAD: &str = r#"
struct FragmentPayload {
    color: vec4<f32>,     // Accumulated premultiplied color
    dist: f32,            // Signed distance to element edge (SDF)
    pos: vec2<f32>,       // Device-space position, the same absolute pixels in every phase
    local: vec2<f32>,     // The same fragment in its element's (or target's) own texel space
    uv: vec2<f32>,        // Normalized box coordinate [0.0..1.0]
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
};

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

"#;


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
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_main(in: Vin) -> Vout {
    var out: Vout;
    let nx = ((in.pos.x - ortho.ox) / ortho.w) * 2.0 - 1.0;
    let ny = 1.0 - ((in.pos.y - ortho.oy) / ortho.h) * 2.0;
    out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
    out.color = in.color;
    out.uv = in.pos / vec2<f32>(ortho.w, ortho.h);
    return out;
}
"#;

/// Surface fragment prologue: the SDF the shape chain resolved against the element box.
pub(crate) const SURFACE_PROLOGUE: &str = r#"
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var payload: FragmentPayload;
    payload.color = vec4<f32>(0.0);
    // Element-local, then device-absolute: an SDF is written against the element, a capture
    // against the surface, and neither has to know which phase it is running in.
    payload.local = in.uv * vec2<f32>(geo.width, geo.height);
    payload.pos = vec2<f32>(geo.x, geo.y) + payload.local;
    payload.uv = in.uv;
    payload.normal = vec3<f32>(0.0, 0.0, 1.0);

    let half_dim = vec2<f32>(geo.width, geo.height) * 0.5;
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
    // `pos - origin` is the texel and `textureDimensions` is the size.
    let accumulated_size = max(
        vec2<f32>(textureDimensions(accumulated_tex, 0)),
        vec2<f32>(1.0),
    );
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
    payload.backdrop = textureSampleLevel(
        backdrop_tex,
        pass_sampler,
        clamp(capture_uv(payload.pos), vec2<f32>(0.0), vec2<f32>(1.0)),
        0.0,
    );
"#;

/// Composite fragment prologue: the layer's content becomes the payload's colour, and the
/// capture its backdrop. A region-sized source must not clamp-sample its edge across the
/// rest of the (larger) output quad; outside the source is transparent.
pub(crate) const COMPOSITE_PROLOGUE: &str = r#"
@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(content_tex, 0));
    let src_sample = in.pos.xy + vec2<f32>(ortho.ox, ortho.oy)
        - vec2<f32>(geo.origin_x, geo.origin_y);
    if (src_sample.x < 0.0 || src_sample.y < 0.0
        || src_sample.x >= size.x || src_sample.y >= size.y) {
        return vec4<f32>(0.0);
    }
    let uv_sample = src_sample / size;

    var payload: FragmentPayload;
    payload.color = textureSampleLevel(content_tex, pass_sampler, uv_sample, 0.0);
    payload.pos = in.pos.xy;
    payload.local = in.pos.xy - vec2<f32>(ortho.ox, ortho.oy);
    payload.uv = uv_sample;
    payload.normal = vec3<f32>(0.0, 0.0, 1.0);
    payload.backdrop = textureSampleLevel(
        backdrop_tex,
        pass_sampler,
        clamp(capture_uv(in.pos.xy), vec2<f32>(0.0), vec2<f32>(1.0)),
        0.0,
    );
    payload.dist = 0.0;
"#;

/// The chain's constants and the level mapping, emitted from the host's single derivation.
///
/// Safe in every phase: it reads no binding. `CAPTURE_SIGMA` comes from
/// `riode_primitives::CAPTURE_SIGMA`, which is itself derived from the tap spacing the engine
/// injects into the downsample shader -- there is no second copy of the number to keep in step.
pub(crate) fn lod_block() -> String {
    format!(
        r#"
/// Sigma, in level-0 texels, one doubling of the capture chain realises: level `k` represents
/// `CAPTURE_SIGMA * 2^(k-1)`. Derived from the downsample kernel's tap spacing plus the
/// reader's reconstruction; see `riode_primitives::capture`.
const CAPTURE_SIGMA: f32 = {sigma};

/// The capture level that blurs by `sigma_px` (device px), for `textureSampleLevel`.
///
/// Level 0 is the *sharp* capture, so a pass states the blur it wants and gets it. Each level
/// is band-limited to its own grid, which is what makes one tap of it a Gaussian rather than a
/// piecewise-linear reconstruction that shows the level's texels.
fn blur_lod(sigma_px: f32) -> f32 {{
    return max(0.0, 1.0 + log2(max(sigma_px, 0.001) / CAPTURE_SIGMA));
}}

/// The same, for a pass that samples with its own Jacobian (`textureSampleGrad`).
///
/// `jac_x`/`jac_y` are the derivatives of the capture uv with respect to screen x/y. Their
/// lengths are the footprint of one output pixel in capture uv, so the larger one times the
/// capture's size is the radius that footprint subtends -- which is what a lens near a curved
/// edge needs, and what an isotropic radius cannot express.
fn blur_lod_jacobian(jac_x: vec2<f32>, jac_y: vec2<f32>) -> f32 {{
    let footprint = max(length(jac_x), length(jac_y)) * max(capture_size().x, capture_size().y);
    return blur_lod(footprint);
}}
"#,
        sigma = crate::foundation::composition::CAPTURE_SIGMA
    )
}

/// The one way a pass asks for a blurred backdrop.
///
/// Emitted only where the group declares a capture, because it reads `backdrop_tex`. A pass
/// states a radius and a coordinate; it never names a level, and nothing in a port has to know
/// that a pyramid exists, that levels are band-limited, or how a radius under the first level is
/// resolved. Changing the chain's representation is a change here and nowhere else.
pub(crate) fn blur_block() -> String {
    r#"
/// What is behind, blurred by `sigma_px` device px, premultiplied.
///
/// Below the chain's first level (`CAPTURE_SIGMA` device px) a level cannot state the radius,
/// and blending level 1 with the sharp level 0 is a mix of a sharp image and a blurred one --
/// a ghost, not a smaller blur. Those radii are four taps on the corners of a square whose
/// half-diagonal is the sigma, over the sharp level: the mean is the centre and the variance is
/// `sigma^2` per axis, which is the same Gaussian at a radius the chain cannot represent.
fn backdrop_blurred(uv_in: vec2<f32>, sigma_px: f32) -> vec4<f32> {
    let uv = clamp(uv_in, vec2<f32>(0.0), vec2<f32>(1.0));
    if (sigma_px < 0.5) {
        return textureSampleLevel(backdrop_tex, pass_sampler, uv, 0.0);
    }
    let lod = blur_lod(sigma_px);
    if (lod >= 1.0) {
        return textureSampleLevel(backdrop_tex, pass_sampler, uv, lod);
    }
    let offset = sigma_px / capture_size();
    var sum = textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv + offset, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler,
        clamp(uv + vec2<f32>(-offset.x, offset.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler,
        clamp(uv + vec2<f32>(offset.x, -offset.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    sum += textureSampleLevel(
        backdrop_tex, pass_sampler, clamp(uv - offset, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0,
    );
    return sum * 0.25;
}
"#
    .to_owned()
}
